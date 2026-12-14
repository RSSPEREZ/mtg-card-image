#![forbid(unsafe_code)]

use clap::Parser;

/// Gera a imagem de uma carta de Magic a partir do nome.
#[derive(Parser)]
#[command(version, about)]
struct Args {}

fn main() {
    let _ = Args::parse();
}
