//! Axum web server: a page for uploading/pasting images, a raw OCR API,
//! and an endpoint that updates and restarts the server.

use std::error::Error;
use std::fs::OpenOptions;
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Query, State};
use axum::http::header::{HeaderName, HeaderValue};
use axum::http::StatusCode;
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::Router;
use serde::Deserialize;

use crate::daemon;
use crate::ocr::{self, OcrConfig};
use crate::updater::{self, UpdateResult};

const MAX_UPLOAD: usize = 20 * 1024 * 1024;

/// Everything the handlers need, including how to restart the server later.
pub struct ServerContext {
    pub cfg: OcrConfig,
    pub host: String,
    pub port: u16,
}

#[derive(Deserialize)]
struct OcrQuery {
    #[serde(default)]
    raw: bool,
}

pub async fn serve(ctx: ServerContext) -> Result<(), Box<dyn Error>> {
    let addr = format!("{}:{}", ctx.host, ctx.port);
    let state = Arc::new(ctx);
    let app = Router::new()
        .route("/", get(index))
        .route(
            "/api/ocr",
            post(ocr_handler).layer(DefaultBodyLimit::max(MAX_UPLOAD)),
        )
        .route("/api/update", post(update_handler))
        .route("/api/update-status", get(update_status_handler))
        .with_state(state);

    let listener = tokio::net::TcpListener::bind(&addr).await?;
    println!("imagetotext server running at http://{addr}");
    axum::serve(listener, app).await?;
    Ok(())
}

async fn index() -> Html<&'static str> {
    Html(include_str!("web/index.html"))
}

async fn ocr_handler(
    State(state): State<Arc<ServerContext>>,
    Query(query): Query<OcrQuery>,
    body: Bytes,
) -> Response {
    if body.is_empty() {
        return (StatusCode::BAD_REQUEST, "No image data received").into_response();
    }

    // OCR is CPU-heavy and blocking – keep it off the Tokio worker threads.
    let bytes = body.to_vec();
    let cfg = state.cfg.clone();
    let raw = query.raw;
    let result = tokio::task::spawn_blocking(
        move || -> Result<(String, Option<String>), ocr::OcrError> {
            let text = if raw {
                ocr::plain_text(&bytes, &cfg)?
            } else {
                ocr::recognize(&bytes, &cfg)?
            };
            Ok((text, updater::available_update()))
        },
    )
    .await;

    match result {
        Ok(Ok((text, update))) => {
            let mut response = (StatusCode::OK, text).into_response();
            if let Some(version) = update
                && let Ok(value) = HeaderValue::from_str(&version)
            {
                response.headers_mut().insert(
                    HeaderName::from_static("x-update-available"),
                    value,
                );
            }
            response
        }
        Ok(Err(e)) => (StatusCode::UNPROCESSABLE_ENTITY, e.to_string()).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

async fn update_status_handler() -> Response {
    match tokio::task::spawn_blocking(updater::available_update).await {
        Ok(Some(version)) => (StatusCode::OK, version).into_response(),
        _ => StatusCode::NO_CONTENT.into_response(),
    }
}

async fn update_handler(State(state): State<Arc<ServerContext>>) -> Response {
    let result = tokio::task::spawn_blocking(updater::update).await;

    match result {
        Ok(Ok(UpdateResult::UpToDate)) => {
            (StatusCode::OK, "Already up to date.\n").into_response()
        }
        Ok(Ok(UpdateResult::Updated(log))) => {
            schedule_restart(state);
            (
                StatusCode::OK,
                format!("Update installed.\n{log}\nServer is restarting…\n"),
            )
                .into_response()
        }
        Ok(Err(e)) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

/// Lets the HTTP response go out first, then spawns a detached helper that
/// waits for this process to exit and starts the freshly installed binary.
fn schedule_restart(state: Arc<ServerContext>) {
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(500)).await;

        let old_pid = std::process::id();
        let binary = updater::binary_path();
        let mut args = vec![
            "server".to_string(),
            "--host".to_string(),
            state.host.clone(),
            "--port".to_string(),
            state.port.to_string(),
            "-d".to_string(), // always come back as a detached process
            "--lang".to_string(),
            state.cfg.lang.clone(),
            "--psm".to_string(),
            state.cfg.psm.to_string(),
        ];
        if let Some(dir) = &state.cfg.tessdata {
            args.push("--tessdata".to_string());
            args.push(dir.display().to_string());
        }

        let quoted: Vec<String> = args.iter().map(|arg| updater::shell_quote(arg)).collect();
        let script = format!(
            "sleep 0.5; while kill -0 {old_pid} 2>/dev/null; do sleep 0.2; done; exec {} {}",
            updater::shell_quote(&binary.display().to_string()),
            quoted.join(" ")
        );

        let paths = daemon::paths().ok();
        let log = match &paths {
            Some(paths) => OpenOptions::new()
                .create(true)
                .append(true)
                .open(&paths.log)
                .ok(),
            None => None,
        };

        let mut command = Command::new("setsid");
        command.arg("sh").arg("-c").arg(&script);
        if let Some(log) = log {
            command.stdout(log.try_clone().unwrap()).stderr(log);
        }
        let _ = command.spawn();

        eprintln!("imagetotext: updating – restarting server in background");
        std::process::exit(0);
    });
}
