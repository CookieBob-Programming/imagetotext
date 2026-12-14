mod layout;
mod ocr;
mod server;

use std::error::Error;
use std::path::PathBuf;

use clap::{Parser, Subcommand};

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
        /// Address to bind
        #[arg(long, default_value = "127.0.0.1")]
        host: String,
        /// Port to listen on
        #[arg(long, default_value_t = 3000)]
        port: u16,
    },
}

fn main() {
    if let Err(error) = run() {
        eprintln!("imagetotext: {error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let cli = Cli::parse();

    let tessdata = ocr::find_tessdata(cli.tessdata.as_deref());
    let lang = cli
        .lang
        .unwrap_or_else(|| ocr::pick_language(tessdata.as_deref()));
    let config = ocr::OcrConfig {
        lang,
        psm: cli.psm,
        tessdata,
    };

    match cli.command {
        Some(Commands::Server { host, port }) => {
            let runtime = tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()?;
            runtime.block_on(server::serve(&host, port, config))?;
        }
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
        }
    }

    Ok(())
}
