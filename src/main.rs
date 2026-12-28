mod cli;
mod compress;
mod dictionary;
mod error;
mod ffi;
mod io;

use std::ffi::OsString;

use clap::Parser;

use crate::cli::{Cli, Command};
use crate::error::Result;

// Run the CLI and convert any domain error into a user-facing exit status.
fn main() {
    if let Err(err) = run() {
        eprintln!("error: {err}");
        std::process::exit(1);
    }
}

// Parse normalized arguments and dispatch to the selected subcommand.
fn run() -> Result<()> {
    let cli = Cli::parse_from(normalized_args());
    match cli.command {
        Command::Dictionary(args) => dictionary::run(args),
        Command::Compress(args) => compress::run(args),
    }
}

// Rewrite legacy short aliases into the long flags declared in clap.
fn normalized_args() -> impl Iterator<Item = OsString> {
    std::env::args_os().map(|arg| match arg.to_str() {
        Some("-br") => "--raw-brotli".into(),
        Some("-zstd") => "--raw-zstd".into(),
        Some("-dcb") => "--delta-compression-brotli".into(),
        Some("-dcz") => "--delta-compression-zstd".into(),
        _ => arg,
    })
}
