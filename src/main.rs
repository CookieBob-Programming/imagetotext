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
    about = "Texterkennung mit positionserhaltender Einrückung",
    arg_required_else_help = true
)]
struct Cli {
    /// Bilddatei, deren Text erkannt werden soll
    image: Option<PathBuf>,

    #[command(subcommand)]
    command: Option<Commands>,

    /// Tesseract-Sprache(n), z. B. eng oder eng+deu
    #[arg(short, long, global = true, value_name = "SPRACHE")]
    lang: Option<String>,

    /// Page Segmentation Mode von Tesseract (6 = ein Textblock)
    #[arg(long, global = true, default_value_t = 6, value_name = "PSM")]
    psm: u8,

    /// Verzeichnis mit *.traineddata und configs/tsv
    #[arg(long, global = true, value_name = "VERZEICHNIS")]
    tessdata: Option<PathBuf>,

    /// Rohen Tesseract-Text ohne Layout-Einrückung ausgeben
    #[arg(long, global = true)]
    raw: bool,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Webserver mit Upload-Seite starten
    Server {
        /// Adresse zum Binden
        #[arg(long, default_value = "127.0.0.1")]
        host: String,
        /// Port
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
            let path = cli.image.ok_or(
                "Kein Bild angegeben. Nutzung: imagetotext <bild.png> oder imagetotext server",
            )?;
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
