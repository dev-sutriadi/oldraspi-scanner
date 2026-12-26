//! Ruztpi Scanner: scan pages over the network and save them as PDF, with OCR.

mod config;
mod export;
mod icon;
mod image;
mod pdf;
mod scan;
mod ui;
mod x;

fn main() {
    if std::env::args().nth(1).as_deref() == Some("--version") {
        println!("rscan {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if let Err(e) = ui::run() {
        eprintln!("rscan: {e}");
        std::process::exit(1);
    }
}
