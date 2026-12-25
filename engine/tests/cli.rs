//! The command-line tool, run as a person would run it.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_seekvo-engine"))
        .args(args)
        .output()
        .expect("the tool runs")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// A fresh, empty folder for one test, removed when dropped.
struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("seekvo-cli-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        TempDir(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn prints_the_usage_when_asked() {
    for args in [&[][..], &["help"], &["--help"], &["-h"]] {
        let output = run(args);
        assert!(output.status.success(), "{args:?}");
        assert!(stdout(&output).starts_with("Usage:"), "{args:?}");
    }
}

#[test]
fn refuses_an_unknown_command_with_the_usage() {
    let output = run(&["serch", "x"]);
    assert!(!output.status.success());
    let error = stderr(&output);
    assert!(error.contains("unknown command: serch"), "{error}");
    assert!(error.contains("Usage:"), "{error}");
}

#[test]
fn refuses_a_mistyped_option_instead_of_searching_for_it() {
    let folder = TempDir::new("option");
    let place = folder.0.to_str().unwrap();
    let output = run(&["scan", place, "invoice", "--limt", "5"]);
    assert!(!output.status.success());
    assert!(stderr(&output).contains("unknown option: --limt"));
}

#[test]
fn refuses_something_that_is_not_a_drive_letter_before_touching_any_drive() {
    for place in ["1", "é:", "CD"] {
        let output = run(&["drive", place]);
        assert!(!output.status.success(), "{place}");
        let error = stderr(&output);
        assert!(error.contains("is not a drive letter"), "{place}: {error}");
    }
}

#[test]
fn says_when_a_folder_cannot_be_read() {
    let folder = TempDir::new("missing");
    let missing = folder.0.join("not-here");
    let output = run(&["scan", missing.to_str().unwrap()]);
    assert!(!output.status.success());
    assert!(!stderr(&output).is_empty());
}

#[test]
fn scans_a_folder_and_finds_a_file_by_name() {
    let folder = TempDir::new("scan");
    let root = &folder.0;
    fs::create_dir_all(root.join("Finance").join("2026")).unwrap();
    fs::write(
        root.join("Finance").join("2026").join("invoice-march.pdf"),
        b"12345",
    )
    .unwrap();
    fs::write(root.join("Finance").join("notes.txt"), b"").unwrap();
    fs::create_dir_all(root.join("Photos")).unwrap();
    fs::write(root.join("Photos").join("invoice-scan.jpg"), b"").unwrap();

    let place = root.to_str().unwrap();
    let output = run(&["scan", place, "invoice", "ext:pdf"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(text.contains("Indexed 3 files and 4 folders"), "{text}");
    assert!(text.contains("1 matches"), "{text}");
    assert!(text.contains("invoice-march.pdf  (5 bytes"), "{text}");
    assert!(!text.contains("invoice-scan.jpg"), "{text}");

    // A path typed with either separator finds the folder itself; adding a word from the file's
    // name finds the file. --path lists a folder's contents.
    for typed in ["finance/2026", "finance\\2026"] {
        let text = stdout(&run(&["scan", place, typed]));
        assert!(text.contains("1 matches"), "{typed}: {text}");
        assert!(text.contains("2026  (changed "), "{typed}: {text}");
        let text = stdout(&run(&["scan", place, typed, "invoice"]));
        assert!(text.contains("invoice-march.pdf"), "{typed}: {text}");
    }
    let output = run(&["scan", place, "finance", "--path", "--limit", "10"]);
    let text = stdout(&output);
    assert!(
        text.contains("notes.txt") && text.contains("invoice-march.pdf"),
        "{text}"
    );

    // With no words, only the numbers.
    let output = run(&["scan", place]);
    assert!(!stdout(&output).contains("matches"));
}

/// Expand the test volume (stored as pieces, see tests/fixtures/README.md) into a full image.
fn write_fixture_image(to: &Path) {
    let packed =
        fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/small-ntfs.bin"))
            .unwrap();
    let header = b"SEEKVO-IMAGE-1\n";
    assert!(packed.starts_with(header));
    let mut image = Vec::new();
    let mut at = header.len();
    while at < packed.len() {
        let offset = u64::from_le_bytes(packed[at..at + 8].try_into().unwrap()) as usize;
        let length = u32::from_le_bytes(packed[at + 8..at + 12].try_into().unwrap()) as usize;
        at += 12;
        if image.len() < offset + length {
            image.resize(offset + length, 0);
        }
        image[offset..offset + length].copy_from_slice(&packed[at..at + length]);
        at += length;
    }
    fs::write(to, image).unwrap();
}

#[test]
fn indexes_an_ntfs_image_and_searches_it() {
    let folder = TempDir::new("image");
    let image = folder.0.join("small.img");
    write_fixture_image(&image);

    let output = run(&["image", image.to_str().unwrap(), "report"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(text.contains("report-q3.pdf"), "{text}");

    let output = run(&["image", image.to_str().unwrap(), "über"]);
    assert!(stdout(&output).contains("Über 📷.jpg"));
}

#[test]
fn refuses_a_file_that_is_not_an_ntfs_image() {
    let folder = TempDir::new("not-image");
    let file = folder.0.join("not.img");
    fs::write(&file, vec![0u8; 64 * 1024]).unwrap();
    let output = run(&["image", file.to_str().unwrap()]);
    assert!(!output.status.success());
    assert!(!stderr(&output).is_empty());
}

#[test]
fn runs_the_benchmark_on_a_small_made_up_drive() {
    let output = run(&["bench", "--files", "2000"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(text.contains("Made-up drive:"), "{text}");
    assert!(text.contains("invoice march 2026"), "{text}");
    assert!(text.contains("rename a folder"), "{text}");

    let output = run(&["bench", "--files", "lots"]);
    assert!(!output.status.success());
    assert!(stderr(&output).contains("--files needs a number"));
}
