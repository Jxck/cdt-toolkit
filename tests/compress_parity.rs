mod common;

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

use common::{cdt, cdt_ok};
use sha2::{Digest, Sha256};
use tempfile::TempDir;

const DCB_MAGIC: &[u8] = &[0xff, 0x44, 0x43, 0x42];
const DCZ_MAGIC: &[u8] = &[0x5e, 0x2a, 0x4d, 0x18, 0x20, 0x00, 0x00, 0x00];

// Create one source file and the smallest viable dictionary for it.
fn sample() -> (TempDir, PathBuf, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("sample.html");
    let dict = dir.path().join("dictionary.dict");
    fs::write(&source, "<html><body>hello hello hello</body></html>").unwrap();
    cdt_ok([
        "dictionary".as_ref(),
        "-s16".as_ref(),
        "-l4".as_ref(),
        "-b4".as_ref(),
        "-f1".as_ref(),
        "-o".as_ref(),
        dict.as_os_str(),
        source.as_os_str(),
    ]);
    (dir, source, dict)
}

fn compress(dict: &Path, out_dir: &Path, formats: &[&str], source: &Path) {
    let mut args = vec![
        "compress".as_ref(),
        "--dict".as_ref(),
        dict.as_os_str(),
        "--output-dir".as_ref(),
        out_dir.as_os_str(),
    ];
    args.extend(formats.iter().map(|format| OsStr::new(*format)));
    args.push(source.as_os_str());
    cdt_ok(args);
}

fn file_names(dir: &Path) -> Vec<String> {
    let mut names = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect::<Vec<_>>();
    names.sort();
    names
}

#[test]
// Verify the CDT wire format: magic, dictionary hash, then exactly the raw codec payload.
fn wrapped_payloads_are_magic_hash_and_raw_payload() {
    let (dir, source, dict) = sample();
    let out_dir = dir.path().join("out");
    compress(&dict, &out_dir, &["-br", "-zstd", "-dcb", "-dcz"], &source);

    let hash = Sha256::digest(fs::read(&dict).unwrap());
    let read = |suffix: &str| fs::read(out_dir.join(format!("sample.html.{suffix}"))).unwrap();
    assert_eq!(read("dcb"), [DCB_MAGIC, &hash, &read("br")].concat());
    assert_eq!(read("dcz"), [DCZ_MAGIC, &hash, &read("zstd")].concat());
}

#[test]
// Each format flag must emit only its own file, and no flags must mean both CDT wrappers.
fn format_flags_select_outputs() {
    let (dir, source, dict) = sample();
    for (index, (formats, expected)) in [
        (&["-br"][..], &["sample.html.br"][..]),
        (&["-zstd"], &["sample.html.zstd"]),
        (&["-dcb"], &["sample.html.dcb"]),
        (&["-dcz"], &["sample.html.dcz"]),
        (&[], &["sample.html.dcb", "sample.html.dcz"]),
    ]
    .into_iter()
    .enumerate()
    {
        let out_dir = dir.path().join(format!("out-{index}"));
        // The source lives outside cwd and output_dir, so outputs fall back to its basename.
        compress(&dict, &out_dir, formats, &source);
        assert_eq!(file_names(&out_dir), expected, "formats: {formats:?}");
    }
}

#[test]
// A failing read must say which file was the problem.
fn missing_dictionary_is_named_in_the_error() {
    let output = cdt(["compress", "--dict", "no-such.dict", "Cargo.toml"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("no-such.dict"));
}

#[test]
// Inputs that map to one output path must be refused before anything is written.
fn colliding_outputs_are_rejected() {
    let (dir, _, dict) = sample();
    let out_dir = dir.path().join("out");
    let inputs = ["x", "y"].map(|parent| {
        let path = dir.path().join(parent).join("same.html");
        fs::create_dir(path.parent().unwrap()).unwrap();
        fs::write(&path, parent).unwrap();
        path
    });
    let args = [
        "compress".as_ref(),
        "--dict".as_ref(),
        dict.as_os_str(),
        "--output-dir".as_ref(),
        out_dir.as_os_str(),
    ];

    let output = cdt(args
        .into_iter()
        .chain(inputs.iter().map(|path| path.as_os_str())));
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    for input in &inputs {
        let input = fs::canonicalize(input).unwrap();
        assert!(stderr.contains(input.to_str().unwrap()), "{stderr}");
    }
    assert!(file_names(&out_dir).is_empty());

    // Naming one file twice is not a collision.
    cdt_ok(args.into_iter().chain([inputs[0].as_os_str(); 2]));
    assert_eq!(file_names(&out_dir), ["same.html.dcb", "same.html.dcz"]);
}
