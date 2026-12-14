//! Axum web server: a page for uploading/pasting images and a raw OCR API.

use std::error::Error;
use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, State};
use axum::http::StatusCode;
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::Router;

use crate::ocr::{self, OcrConfig};

const MAX_UPLOAD: usize = 20 * 1024 * 1024;

pub async fn serve(host: &str, port: u16, cfg: OcrConfig) -> Result<(), Box<dyn Error>> {
    let state = Arc::new(cfg);
    let app = Router::new()
        .route("/", get(index))
        .route(
            "/api/ocr",
            post(ocr_handler).layer(DefaultBodyLimit::max(MAX_UPLOAD)),
        )
        .with_state(state);

    let addr = format!("{host}:{port}");
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    println!("imagetotext server running at http://{addr}");
    axum::serve(listener, app).await?;
    Ok(())
}

async fn index() -> Html<&'static str> {
    Html(include_str!("web/index.html"))
}

async fn ocr_handler(State(cfg): State<Arc<OcrConfig>>, body: Bytes) -> Response {
    if body.is_empty() {
        return (StatusCode::BAD_REQUEST, "No image data received").into_response();
    }

    // OCR is CPU-heavy and blocking – keep it off the Tokio worker threads.
    let bytes = body.to_vec();
    let cfg = cfg.as_ref().clone();
    let result = tokio::task::spawn_blocking(move || ocr::recognize(&bytes, &cfg)).await;

    match result {
        Ok(Ok(text)) => (StatusCode::OK, text).into_response(),
        Ok(Err(e)) => (StatusCode::UNPROCESSABLE_ENTITY, e.to_string()).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}
