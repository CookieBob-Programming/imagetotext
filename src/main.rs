mod daemon;
mod layout;
mod ocr;
mod server;
mod updater;

use std::error::Error;
use std::path::PathBuf;

use clap::{Parser, Subcommand};

use crate::ocr::OcrConfig;
use crate::updater::UpdateResult;

#[derive(Parser, Debug)]
#[command(
    name = "imagetotext",
    version,
    about = "Text recognition with layout-preserving indentation",
    arg_required_else_help = true
)]
struct Cli {
    /// Image file whose text should be recognized
    image: Option<PathBuf>,

    #[command(subcommand)]
    command: Option<Commands>,

    /// Tesseract language(s), e.g. eng or eng+deu
    #[arg(short, long, global = true, value_name = "LANG")]
    lang: Option<String>,

    /// Tesseract page segmentation mode (6 = single text block)
    #[arg(long, global = true, default_value_t = 6, value_name = "PSM")]
    psm: u8,

    /// Directory with *.traineddata and configs/tsv
    #[arg(long, global = true, value_name = "DIR")]
    tessdata: Option<PathBuf>,

    /// Print plain Tesseract text without layout reconstruction
    #[arg(long, global = true)]
    raw: bool,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Start the web server with the upload page
    Server {
        /// Run the server in the background
        #[arg(short, long)]
        daemon: bool,
        /// Address to bind
        #[arg(long, default_value = "127.0.0.1")]
        host: String,
        /// Port to listen on
        #[arg(long, default_value_t = 3000)]
        port: u16,
        #[command(subcommand)]
        action: Option<ServerAction>,
    },
    /// Update imagetotext from GitHub
    Update,
}

#[derive(Subcommand, Debug)]
enum ServerAction {
    /// Stop a running background server
    Stop,
}

fn main() {
    if let Err(error) = run() {
        eprintln!("imagetotext: {error}");
        std::process::exit(1);
    }
}

/// Builds the argument list a restarted/background server needs to keep the
/// same configuration.
fn server_args(host: &str, port: u16, config: &OcrConfig) -> Vec<String> {
    let mut args = vec![
        "server".to_string(),
        "--host".to_string(),
        host.to_string(),
        "--port".to_string(),
        port.to_string(),
        "--lang".to_string(),
        config.lang.clone(),
        "--psm".to_string(),
        config.psm.to_string(),
    ];
    if let Some(dir) = &config.tessdata {
        args.push("--tessdata".to_string());
        args.push(dir.display().to_string());
    }
    args
}

fn run() -> Result<(), Box<dyn Error>> {
    let cli = Cli::parse();

    let tessdata = ocr::find_tessdata(cli.tessdata.as_deref());
    let lang = cli
        .lang
        .unwrap_or_else(|| ocr::pick_language(tessdata.as_deref()));
    let config = OcrConfig {
        lang,
        psm: cli.psm,
        tessdata,
    };

    match cli.command {
        Some(Commands::Server {
            daemon: background,
            host,
            port,
            action,
        }) => match action {
            Some(ServerAction::Stop) => daemon::stop()?,
            None => {
                daemon::write_own_pid()?;
                if background {
                    let binary = std::env::current_exe()?;
                    let args = server_args(&host, port, &config);
                    daemon::start(&binary, &args)?;
                } else {
                    let runtime = tokio::runtime::Builder::new_multi_thread()
                        .enable_all()
                        .build()?;
                    runtime.block_on(server::serve(server::ServerContext {
                        cfg: config,
                        host,
                        port,
                    }))?;
                }
            }
        },
        Some(Commands::Update) => match updater::update().map_err(|e| format!("{e}"))? {
            UpdateResult::UpToDate => println!("imagetotext is already up to date."),
            UpdateResult::Updated(log) => println!("imagetotext updated successfully.\n{log}"),
        },
        None => {
            let path = cli
                .image
                .ok_or("No image provided. Usage: imagetotext <image.png> or imagetotext server")?;
            let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let text = if cli.raw {
                ocr::plain_text(&bytes, &config)?
            } else {
                ocr::recognize(&bytes, &config)?
            };
            println!("{text}");

            // Keep stdout clean for piping: the notice goes to stderr.
            if let Some(version) = updater::available_update() {
                eprintln!(
                    "Update available: v{version} (you have v{}). Run: imagetotext update",
                    env!("CARGO_PKG_VERSION")
                );
            }
        }
    }

    Ok(())
}
