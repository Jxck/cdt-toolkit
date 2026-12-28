mod ranges;
mod select;
mod slices;

use std::path::PathBuf;

use base64::Engine;
use sha2::{Digest, Sha256};

use crate::cli::DictionaryArgs;
use crate::error::{Error, Result};
use crate::io::{canonicalized_inputs, read_file, relative_path, write_file};

struct SourceFile {
    rel_path: String,
    data: Vec<u8>,
}

// Build a raw shared dictionary from the input corpus and write it to the requested path.
pub fn run(args: DictionaryArgs) -> Result<()> {
    validate(&args)?;

    let sources = read_sources(&args.inputs)?;
    if args.verbose {
        eprintln!(
            "reading {} files ({} bytes)",
            sources.len(),
            sources
                .iter()
                .map(|source| source.data.len())
                .sum::<usize>()
        );
    }

    let dictionary = build(&sources, &args)?;
    let hash = dictionary_hash(&dictionary);
    let output_path = match (args.output_dir, args.output) {
        (Some(dir), _) => dir.join(format!("{}.dict", hex(&hash))),
        (None, Some(path)) => path,
        (None, None) => PathBuf::from("dictionary.dict"),
    };
    write_file(&output_path, &dictionary)?;

    if args.verbose {
        let hash = base64::engine::general_purpose::STANDARD.encode(hash);
        eprintln!();
        eprintln!(
            "wrote {} ({} bytes)",
            output_path.display(),
            dictionary.len()
        );
        eprintln!("sha256: :{hash}:");
    }

    println!("{}", output_path.display());
    Ok(())
}

// Compute the SHA-256 that names dictionary files and identifies them in CDT payloads.
pub fn dictionary_hash(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

// Reject option combinations that clap cannot express.
fn validate(args: &DictionaryArgs) -> Result<()> {
    if args.output.is_some() && args.output_dir.is_some() {
        return Err(Error::message(
            "--output and --output-dir are mutually exclusive",
        ));
    }
    if [
        args.size,
        args.slice_length,
        args.block_length,
        args.min_frequency,
    ]
    .contains(&0)
    {
        return Err(Error::message("options must be positive"));
    }
    if args.block_length < args.slice_length {
        return Err(Error::message("block length must be >= slice length"));
    }
    Ok(())
}

// Load the corpus in its canonical order.
fn read_sources(inputs: &[PathBuf]) -> Result<Vec<SourceFile>> {
    let cwd = std::env::current_dir()?;
    canonicalized_inputs(inputs, &cwd)?
        .iter()
        .map(|path| {
            Ok(SourceFile {
                rel_path: relative_path(path, &cwd),
                data: read_file(path)?,
            })
        })
        .collect()
}

// Turn the corpus into dictionary bytes: index shared slices, select blocks, concatenate them.
fn build(sources: &[SourceFile], args: &DictionaryArgs) -> Result<Vec<u8>> {
    let index = slices::index_slices(sources, args.slice_length, args.min_frequency, args.verbose);
    if index.scores.is_empty() {
        return Err(Error::message("no slices found matching criteria"));
    }
    if args.verbose {
        eprintln!(
            "qualified {} slices (freq >= {})",
            index.scores.len(),
            args.min_frequency
        );
    }

    let selected = select::select_ranges(
        index,
        args.size,
        args.slice_length,
        args.block_length,
        args.verbose,
    );

    // Emit ranges in stable file/range order so identical input produces identical dictionary bytes.
    let mut dictionary = Vec::new();
    for (source, ranges) in sources.iter().zip(selected) {
        for range in ranges {
            dictionary.extend_from_slice(&source.data[range]);
        }
    }
    Ok(dictionary)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
