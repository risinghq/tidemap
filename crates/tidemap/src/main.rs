//! The `tidemap` command: draw a map spec as SVG, PNG or PDF.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use tidemap::{Error, Spec, output, render_svg};

#[derive(Parser)]
#[command(version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Draw a map. Grid paths in the spec are relative to the spec's folder.
    Render {
        /// The map spec, as JSON.
        spec: PathBuf,
        /// The output file; its extension picks SVG, PNG or PDF.
        #[arg(short, long)]
        output: PathBuf,
        /// Pixels per inch for PNG.
        #[arg(long, default_value_t = output::DPI)]
        dpi: f64,
    },
}

fn main() -> ExitCode {
    let Command::Render { spec, output, dpi } = Cli::parse().command;
    match render(&spec, &output, dpi) {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("tidemap: {why}");
            ExitCode::FAILURE
        }
    }
}

fn render(spec_path: &Path, out: &Path, dpi: f64) -> Result<(), Error> {
    let text = std::fs::read_to_string(spec_path).map_err(|why| Error::io(spec_path, why))?;
    let spec: Spec = serde_json::from_str(&text)
        .map_err(|why| Error::Spec(format!("{}: {why}", spec_path.display())))?;
    let base = spec_path.parent().unwrap_or(Path::new("."));
    let svg = render_svg(&spec, base)?;
    let extension = out
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    let bytes = match extension.as_deref() {
        Some("svg") => svg.into_bytes(),
        Some("png") => output::png(&svg, dpi)?,
        Some("pdf") => output::pdf(&svg)?,
        _ => {
            return Err(Error::Spec(format!(
                "{}: the output must end in .svg, .png or .pdf",
                out.display()
            )));
        }
    };
    std::fs::write(out, bytes).map_err(|why| Error::io(out, why))
}
