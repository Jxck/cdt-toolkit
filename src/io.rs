use std::fs;
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};

// Render a path relative to cwd when possible, falling back to the original path.
pub fn relative_path(path: &Path, cwd: &Path) -> String {
    match path.strip_prefix(cwd) {
        Ok(relative) => relative.to_string_lossy().into_owned(),
        Err(_) => path.to_string_lossy().into_owned(),
    }
}

// Canonicalize, sort, and deduplicate user-provided inputs before processing.
pub fn canonicalized_inputs(inputs: &[PathBuf], cwd: &Path) -> Result<Vec<PathBuf>> {
    let mut paths = Vec::with_capacity(inputs.len());
    for input in inputs {
        let path = fs::canonicalize(input).map_err(|err| {
            Error::message(format!("failed to canonicalize {}: {err}", input.display()))
        })?;
        paths.push(path);
    }
    // Sorting and deduping here makes later selection deterministic across repeated inputs.
    paths.sort_by_key(|path| relative_path(path, cwd));
    paths.dedup();
    Ok(paths)
}

// Read a whole file, naming the path in the error.
pub fn read_file(path: &Path) -> Result<Vec<u8>> {
    fs::read(path)
        .map_err(|err| Error::message(format!("failed to read {}: {err}", path.display())))
}

// Write a whole file, creating its parent directory and naming the path in the error.
pub fn write_file(path: &Path, contents: &[u8]) -> Result<()> {
    path.parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| fs::write(path, contents))
        .map_err(|err| Error::message(format!("failed to write {}: {err}", path.display())))
}
