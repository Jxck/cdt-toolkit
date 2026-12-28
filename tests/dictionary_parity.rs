mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::{cdt, cdt_ok};

#[test]
// Smoke-test that the compiled CLI starts and clap can render help text.
fn cli_help_works() {
    cdt_ok(["--help"]);
}

#[test]
// Ensure dictionary generation is byte-stable for identical inputs and parameters.
fn dictionary_generation_is_deterministic() {
    let inputs =
        ["rfc9842.html", "rfc9111.html"].map(|name| Path::new("tests/fixtures/html").join(name));
    let [first, second] = [(); 2].map(|()| build_dictionary(&inputs, 128, 8, 64, 1));
    assert_eq!(first, second);
}

#[test]
// Invalid option combinations must be rejected before any work happens.
fn invalid_options_are_rejected() {
    for args in [
        &["-s", "0"][..],
        &["-l", "8", "-b", "4"],
        &["-o", "a.dict", "-d", "dir"],
    ] {
        let output = cdt(["dictionary"].iter().chain(args).chain(&["Cargo.toml"]));
        assert_eq!(output.status.code(), Some(1), "args: {args:?}");
    }
}

#[test]
// Files shorter than one block must still offer their shared bytes.
fn files_shorter_than_a_block_are_used() {
    let dir = tempfile::tempdir().unwrap();
    let write = |name: &str, body: &str| {
        let path = dir.path().join(name);
        fs::write(&path, body).unwrap();
        path
    };
    let short = [
        write("a.txt", "xxxxCOMMONyyyy"),
        write("b.txt", "zzzzCOMMONwwww"),
        // Shorter than a single slice, so it has nothing to offer.
        write("c.txt", "COM"),
        write("d.txt", ""),
    ];
    assert_eq!(build_dictionary(&short, 1024, 6, 4096, 2), b"COMMON");

    // A long file in the corpus must not hide what the short ones share.
    let mut mixed = short.to_vec();
    mixed.push(write("e.txt", &"0123456789".repeat(1000)));
    assert_eq!(build_dictionary(&mixed, 1024, 6, 4096, 2), b"COMMON");
}

#[test]
// Regression guard: dictionary output must match the checked-in baseline byte-for-byte.
fn html_dictionary_matches_baseline() {
    assert_dictionary_matches_baseline(
        "tests/fixtures/html",
        "html",
        "tests/fixtures/oracle/html.dict",
        8192,
        12,
        1024,
        3,
    );
}

#[test]
// Regression guard: JavaScript dictionary output must match the checked-in baseline byte-for-byte.
fn js_dictionary_matches_baseline() {
    assert_dictionary_matches_baseline(
        "tests/fixtures/js",
        "js",
        "tests/fixtures/oracle/js.dict",
        8192,
        8,
        2048,
        2,
    );
}

#[test]
// Regression guard: CSS dictionary output must match the checked-in baseline byte-for-byte.
fn css_dictionary_matches_baseline() {
    assert_dictionary_matches_baseline(
        "tests/fixtures/css",
        "css",
        "tests/fixtures/oracle/css.dict",
        8192,
        8,
        1024,
        2,
    );
}

// Run cdt dictionary with explicit parameters and return the emitted bytes.
fn build_dictionary(
    inputs: &[PathBuf],
    size: usize,
    slice_length: usize,
    block_length: usize,
    min_frequency: usize,
) -> Vec<u8> {
    let dir = tempfile::tempdir().unwrap();
    let out_path = dir.path().join("candidate.dict");
    let mut args = vec!["dictionary".into(), "-o".into(), out_path.clone().into()];
    for (flag, value) in [
        ("-s", size),
        ("-l", slice_length),
        ("-b", block_length),
        ("-f", min_frequency),
    ] {
        args.push(flag.into());
        args.push(value.to_string().into());
    }
    args.extend(inputs.iter().map(|input| input.clone().into_os_string()));
    cdt_ok(args);
    fs::read(out_path).unwrap()
}

fn assert_dictionary_matches_baseline(
    fixtures_dir: &str,
    extension: &str,
    baseline_path: &str,
    size: usize,
    slice_length: usize,
    block_length: usize,
    min_frequency: usize,
) {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let baseline = manifest_dir.join(baseline_path);

    // Keep fixture ordering explicit so the parity check stays stable across filesystems.
    let mut inputs: Vec<PathBuf> = fs::read_dir(manifest_dir.join(fixtures_dir))
        .expect("failed to read fixture dir")
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|candidate| candidate == extension)
        })
        .collect();
    inputs.sort();

    let candidate = build_dictionary(&inputs, size, slice_length, block_length, min_frequency);
    let expected = fs::read(&baseline)
        .expect("baseline dictionary missing; see tests/fixtures/README.md for how to regenerate");
    // Strict byte equality, not just a shape check.
    assert_eq!(
        candidate.len(),
        expected.len(),
        "dictionary byte length differs from baseline"
    );
    assert_eq!(candidate, expected, "dictionary body differs from baseline");
}
