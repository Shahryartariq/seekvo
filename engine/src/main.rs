//! Command-line front end for trying the engine out.

use std::hint::black_box;
use std::path::Path;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use seekvo_engine::{Index, Kind, Query, Scope, mft, ntfs, scan, synthetic};

const USAGE: &str = "\
Usage:
  seekvo-engine drive <letter> [words...] [--path] [--limit N]
                      [--reader table|records]
      Index a whole NTFS drive from its file table, then search it.
      Windows only, from an administrator terminal.
      --reader table (the default) reads the table off the drive, with
      file sizes. --reader records asks Windows for a summary of each
      record instead: no sizes, but quick when Windows has the drive's
      table in memory already.
  seekvo-engine watch <letter> [words...] [--path] [--limit N]
                      [--seconds S] [--saved FILE]
      Index a whole NTFS drive, then keep the index current as files
      are created, renamed, moved, resized and deleted, and repeat the
      search after each change. Stops after S seconds, or with Ctrl+C.
      With --saved, the index is kept in FILE: the next start loads it
      and catches up from the drive's change journal instead of reading
      the drive again. Windows only, from an administrator terminal.
  seekvo-engine image <file> [words...] [--path] [--limit N]
      Index an NTFS volume saved as an image file, then search it.
      Works anywhere.
  seekvo-engine scan <folder> [words...] [--path] [--limit N]
      Index a folder by walking it, then search it. Works anywhere.
  seekvo-engine bench [--files N]
      Build a made-up drive (one million files unless told otherwise)
      and time a set of searches on it.

With no words, drive, watch, image and scan only print the index numbers.

Search words:
  All words must match, in any order and any letter case.
  ext:pdf keeps only files with that extension.
  --path also lists everything inside a folder whose name matches.
  Anything else starting with -- is refused as an unknown option.";

/// Why the tool stopped.
enum Stop {
    /// The command line was wrong; the usage text helps.
    Usage(String),
    /// The command was fine but the work failed.
    Failed(String),
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let outcome = match args.first().map(String::as_str) {
        Some("drive") => run_drive(&args[1..]),
        Some("watch") => run_watch(&args[1..]),
        Some("image") => run_image(&args[1..]),
        Some("scan") => run_scan(&args[1..]),
        Some("bench") => run_bench(&args[1..]),
        Some("help" | "--help" | "-h") | None => {
            println!("{USAGE}");
            Ok(())
        }
        Some(other) => Err(Stop::Usage(format!("unknown command: {other}"))),
    };
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(Stop::Usage(message)) => {
            eprintln!("{message}\n\n{USAGE}");
            ExitCode::FAILURE
        }
        Err(Stop::Failed(message)) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

/// How `drive` gets a drive's file records.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reader {
    Table,
    Records,
}

/// What `drive`, `image` and `scan` take after the command name.
struct Target<'a> {
    /// The drive letter, the image file or the folder.
    place: &'a str,
    query: Query,
    limit: usize,
    reader: Reader,
    /// For `watch`: how long to keep going. Forever when not given.
    seconds: Option<u64>,
    /// For `watch`: the file to keep the index in between runs.
    saved: Option<&'a str>,
}

fn parse_target<'a>(args: &'a [String], what: &str) -> Result<Target<'a>, Stop> {
    let mut place: Option<&str> = None;
    let mut words: Vec<&str> = Vec::new();
    let mut scope = Scope::Smart;
    let mut limit = 20usize;
    let mut reader = Reader::Table;
    let mut seconds = None;
    let mut saved = None;

    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--path" => scope = Scope::Path,
            "--limit" => limit = number_after(&mut rest, "--limit")?,
            "--seconds" => seconds = Some(number_after(&mut rest, "--seconds")? as u64),
            "--saved" => {
                saved = Some(
                    rest.next()
                        .map(String::as_str)
                        .ok_or_else(|| Stop::Usage("--saved needs a file name".to_owned()))?,
                )
            }
            "--reader" => {
                reader = match rest.next().map(String::as_str) {
                    Some("table") => Reader::Table,
                    Some("records") => Reader::Records,
                    _ => return Err(Stop::Usage("--reader needs table or records".to_owned())),
                }
            }
            // A mistyped option would otherwise be searched for as a word.
            other if other.starts_with("--") => {
                return Err(Stop::Usage(format!("unknown option: {other}")));
            }
            other if place.is_none() => place = Some(other),
            other => words.push(other),
        }
    }
    Ok(Target {
        place: place.ok_or_else(|| Stop::Usage(format!("this command needs {what}")))?,
        query: Query::parse(&words.join(" ")).with_scope(scope),
        limit,
        reader,
        seconds,
        saved,
    })
}

/// Accept "C", "c:" and "C:\". Only A to Z are drive letters.
fn drive_letter(place: &str) -> Result<char, Stop> {
    let mut chars = place
        .trim_end_matches(['\\', '/'])
        .trim_end_matches(':')
        .chars();
    match (chars.next(), chars.next()) {
        (Some(letter), None) if letter.is_ascii_alphabetic() => Some(letter),
        _ => None,
    }
    .map(|letter| letter.to_ascii_uppercase())
    .ok_or_else(|| Stop::Usage(format!("{place} is not a drive letter")))
}

fn run_drive(args: &[String]) -> Result<(), Stop> {
    let target = parse_target(args, "a drive letter")?;
    let letter = drive_letter(target.place)?;
    let started = Instant::now();
    let (records, damaged) = match target.reader {
        Reader::Table => {
            let table = ntfs::read_file_table(letter).map_err(|e| Stop::Failed(e.to_string()))?;
            (table.records, table.damaged)
        }
        Reader::Records => {
            let records = ntfs::read_records(letter).map_err(|e| Stop::Failed(e.to_string()))?;
            (records, 0)
        }
    };
    let read = started.elapsed();
    let (index, stats) = ntfs::build_index(&format!("{letter}:\\"), &records)
        .map_err(|e| Stop::Failed(e.to_string()))?;
    let total = started.elapsed();
    drop(records);
    println!(
        "Indexed {} files and {} folders on {}: in {} ({} reading the {}, {} arranging; {} of memory).",
        group(stats.files),
        group(stats.dirs),
        letter,
        millis(total),
        millis(read),
        match target.reader {
            Reader::Table => "file table",
            Reader::Records => "records from Windows",
        },
        millis(total - read),
        megabytes(index.memory_bytes()),
    );
    if damaged > 0 {
        println!(
            "Skipped {} records that were being written.",
            group(damaged)
        );
    }
    if stats.unreachable > 0 {
        println!(
            "Left out {} records with no reachable folder.",
            group(stats.unreachable)
        );
    }
    search_and_print(&index, &target);
    Ok(())
}

fn run_watch(args: &[String]) -> Result<(), Stop> {
    let target = parse_target(args, "a drive letter")?;
    let letter = drive_letter(target.place)?;
    let failed = |error: &dyn std::fmt::Display| Stop::Failed(error.to_string());

    let started = Instant::now();
    let (mut live, start) = match target.saved {
        Some(file) => ntfs::LiveDrive::open_saved(letter, Path::new(file)),
        None => {
            ntfs::LiveDrive::open(letter).map(|live| (live, ntfs::Start::ReadInFull(String::new())))
        }
    }
    .map_err(|e| failed(&e))?;
    let took = started.elapsed();
    let stats = live.stats();
    match &start {
        ntfs::Start::FromSaved => println!(
            "Loaded {} files and {} folders on {}: from the saved index in {} ({} of that catching up on {} that changed since the save).",
            group(stats.files),
            group(stats.dirs),
            letter,
            millis(took),
            millis(live.caught_up_in()),
            group(live.caught_up()),
        ),
        ntfs::Start::ReadInFull(why) => {
            if !why.is_empty() {
                println!("Reading the drive in full: {why}.");
            }
            println!(
                "Indexed {} files and {} folders on {}: in {} ({} of that catching up on {} that changed while reading).",
                group(stats.files),
                group(stats.dirs),
                letter,
                millis(took),
                millis(live.caught_up_in()),
                group(live.caught_up()),
            );
        }
    }
    let save = |live: &ntfs::LiveDrive| -> Result<(), Stop> {
        let Some(file) = target.saved else {
            return Ok(());
        };
        let started = Instant::now();
        live.save(Path::new(file))
            .map_err(|e| Stop::Failed(format!("cannot save the index to {file}: {e}")))?;
        let bytes = std::fs::metadata(file).map(|m| m.len()).unwrap_or(0);
        println!(
            "Saved the index to {file} in {} ({}).",
            millis(started.elapsed()),
            file_size(bytes)
        );
        Ok(())
    };
    if matches!(start, ntfs::Start::ReadInFull(_)) {
        save(&live)?;
    }
    search_and_print(live.index().map_err(|e| failed(&e))?, &target);
    println!("Watching {letter}: for changes.");

    let deadline = target
        .seconds
        .map(|seconds| Instant::now() + Duration::from_secs(seconds));
    while deadline.is_none_or(|deadline| Instant::now() < deadline) {
        std::thread::sleep(Duration::from_secs(1));

        let started = Instant::now();
        let changed = live.poll().map_err(|e| failed(&e))?;
        let polled = started.elapsed();
        if changed == 0 {
            continue;
        }
        let how = if live.needs_rebuild() {
            let started = Instant::now();
            live.index().map_err(|e| failed(&e))?;
            format!(
                "read in {}, index built afresh in {}",
                millis(polled),
                millis(started.elapsed())
            )
        } else {
            format!("index updated in {}", millis(polled))
        };
        let stats = live.stats();
        println!(
            "{} changed: {how}. Now {} files and {} folders.",
            group(changed),
            group(stats.files),
            group(stats.dirs),
        );
        search_and_print(live.index().map_err(|e| failed(&e))?, &target);
    }
    save(&live)
}

fn run_image(args: &[String]) -> Result<(), Stop> {
    let target = parse_target(args, "an image file")?;
    let mut file = std::fs::File::open(target.place)
        .map_err(|e| Stop::Failed(format!("cannot open {}: {e}", target.place)))?;

    let started = Instant::now();
    let table = mft::read_file_table(&mut file).map_err(|e| Stop::Failed(e.to_string()))?;
    let (index, stats) = ntfs::build_index(std::path::MAIN_SEPARATOR_STR, &table.records)
        .map_err(|e| Stop::Failed(e.to_string()))?;
    let took = started.elapsed();
    println!(
        "Indexed {} files and {} folders in {} ({} of memory).",
        group(stats.files),
        group(stats.dirs),
        millis(took),
        megabytes(index.memory_bytes()),
    );
    if table.damaged > 0 {
        println!("Skipped {} damaged records.", group(table.damaged));
    }
    search_and_print(&index, &target);
    Ok(())
}

fn run_scan(args: &[String]) -> Result<(), Stop> {
    let target = parse_target(args, "a folder")?;

    let started = Instant::now();
    let (index, stats) =
        scan::scan_dir(Path::new(target.place)).map_err(|e| Stop::Failed(e.to_string()))?;
    let took = started.elapsed();
    println!(
        "Indexed {} files and {} folders in {} ({} of memory).",
        group(stats.files),
        group(stats.dirs),
        millis(took),
        megabytes(index.memory_bytes()),
    );
    if stats.skipped > 0 {
        println!("Skipped {} that could not be read.", group(stats.skipped));
    }
    search_and_print(&index, &target);
    Ok(())
}

/// A day as year-month-day, from seconds since the start of 1970 (UTC).
fn date(seconds: u32) -> String {
    // Days to a calendar date, by Howard Hinnant's method: count from
    // 1 March of year 0, in 400-year cycles, so leap days fall at the end.
    let days = i64::from(seconds / 86_400) + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

fn search_and_print(index: &Index, target: &Target) {
    if target.query.is_empty() {
        return;
    }
    let started = Instant::now();
    let result = index.search(&target.query, target.limit);
    let took = started.elapsed();
    println!("{} matches in {}.", group(result.total), millis(took));
    for &id in &result.hits {
        let Some(path) = index.path(id) else {
            continue;
        };
        let size = match (index.kind(id), index.size(id)) {
            (Some(Kind::File), Some(size)) => Some(file_size(size)),
            _ => None,
        };
        let changed = index.modified(id).map(date);
        match (size, changed) {
            (Some(size), Some(changed)) => println!("  {path}  ({size}, changed {changed})"),
            (Some(size), None) => println!("  {path}  ({size})"),
            (None, Some(changed)) => println!("  {path}  (changed {changed})"),
            (None, None) => println!("  {path}"),
        }
    }
    if result.total > result.hits.len() {
        println!("  (showing the best {})", result.hits.len());
    }
}

fn run_bench(args: &[String]) -> Result<(), Stop> {
    let mut files = 1_000_000usize;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--files" => files = number_after(&mut rest, "--files")?,
            other => return Err(Stop::Usage(format!("unknown option: {other}"))),
        }
    }

    let started = Instant::now();
    let index = synthetic::build(files).map_err(|e| Stop::Failed(e.to_string()))?;
    let built = started.elapsed();
    println!(
        "Made-up drive: {} entries, built in {}, {} of memory.",
        group(index.len()),
        millis(built),
        megabytes(index.memory_bytes()),
    );
    println!();
    println!(
        "{:<28} {:>10} {:>10} {:>10}",
        "search", "matches", "median", "slowest"
    );

    let cases: [(&str, Scope); 9] = [
        ("invoice", Scope::Smart),
        ("invoice march 2026", Scope::Smart),
        ("react index", Scope::Smart),
        ("node_modules react", Scope::Path),
        ("ext:jpg", Scope::Smart),
        ("img_10 hunza", Scope::Smart),
        ("statement ext:pdf", Scope::Smart),
        ("e", Scope::Smart),
        ("zzzz", Scope::Smart),
    ];
    for (text, scope) in cases {
        let query = Query::parse(text).with_scope(scope);
        let (total, median, slowest) = time_search(&index, &query);
        let label = match scope {
            Scope::Smart => text.to_owned(),
            Scope::Path => format!("{text} --path"),
        };
        println!(
            "{:<28} {:>10} {:>10} {:>10}",
            label,
            group(total),
            millis(median),
            millis(slowest)
        );
    }

    drop(index);
    let rounds = 50;
    let (entries, times) =
        synthetic::time_changes(files, rounds).map_err(|e| Stop::Failed(e.to_string()))?;
    println!();
    println!(
        "Changes made in place, on a fresh made-up drive of {} entries ({rounds} of each):",
        group(entries)
    );
    println!();
    println!("{:<39} {:>10} {:>10}", "change", "median", "slowest");
    for time in times {
        println!(
            "{:<39} {:>10} {:>10}",
            time.label,
            format!("{:.3} ms", time.median.as_secs_f64() * 1000.0),
            format!("{:.3} ms", time.slowest.as_secs_f64() * 1000.0),
        );
    }
    Ok(())
}

/// Run one search 30 times and report the match count, the median time and
/// the slowest time.
fn time_search(index: &Index, query: &Query) -> (usize, Duration, Duration) {
    const RUNS: usize = 30;
    let mut times = Vec::with_capacity(RUNS);
    let mut total = 0;
    for _ in 0..RUNS {
        let started = Instant::now();
        let result = index.search(black_box(query), 50);
        times.push(started.elapsed());
        total = black_box(result).total;
    }
    times.sort_unstable();
    (total, times[RUNS / 2], times[RUNS - 1])
}

fn number_after<'a>(
    rest: &mut impl Iterator<Item = &'a String>,
    option: &str,
) -> Result<usize, Stop> {
    let value = rest
        .next()
        .ok_or_else(|| Stop::Usage(format!("{option} needs a number")))?;
    value
        .replace(['_', ','], "")
        .parse()
        .map_err(|_| Stop::Usage(format!("{option} needs a number, got {value}")))
}

fn millis(duration: Duration) -> String {
    let ms = duration.as_secs_f64() * 1000.0;
    if ms >= 100.0 {
        format!("{ms:.0} ms")
    } else {
        format!("{ms:.1} ms")
    }
}

fn megabytes(bytes: usize) -> String {
    format!("{:.0} MB", bytes as f64 / (1024.0 * 1024.0))
}

/// 1536 -> "1.5 KB"
fn file_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["bytes", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} bytes")
    } else if value >= 100.0 {
        format!("{value:.0} {}", UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// 1234567 -> "1,234,567"
fn group(number: usize) -> String {
    let digits = number.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(words: &[&str]) -> Vec<String> {
        words.iter().map(|word| (*word).to_owned()).collect()
    }

    fn usage_message(outcome: Result<impl Sized, Stop>) -> String {
        match outcome {
            Err(Stop::Usage(message)) => message,
            Err(Stop::Failed(message)) => panic!("expected a usage error, got: {message}"),
            Ok(_) => panic!("expected a usage error, got success"),
        }
    }

    #[test]
    fn reads_a_drive_letter_written_in_any_usual_way() {
        for place in ["C", "c", "c:", "C:\\", "c:/", "Z:"] {
            let letter = drive_letter(place).unwrap_or_else(|_| panic!("{place}"));
            assert!(letter == 'C' || letter == 'Z', "{place}");
        }
    }

    #[test]
    fn refuses_anything_that_is_not_a_drive_letter() {
        for place in ["1", "1:", "é:", "-", "CD", "", ":", "\\"] {
            let message = usage_message(drive_letter(place));
            assert!(
                message.contains("is not a drive letter"),
                "{place}: {message}"
            );
        }
    }

    #[test]
    fn reads_the_place_words_and_options() {
        let all = args(&[
            "C:", "invoice", "--path", "march", "--limit", "5", "ext:pdf",
        ]);
        let target = parse_target(&all, "a drive letter").ok().unwrap();
        assert_eq!(target.place, "C:");
        assert_eq!(target.query.terms, ["invoice", "march"]);
        assert_eq!(target.query.ext.as_deref(), Some("pdf"));
        assert_eq!(target.query.scope, Scope::Path);
        assert_eq!(target.limit, 5);
    }

    #[test]
    fn refuses_an_unknown_option_instead_of_searching_for_it() {
        for all in [
            args(&["C:", "invoice", "--limt", "5"]),
            args(&["--pathh", "C:"]),
        ] {
            let message = usage_message(parse_target(&all, "a drive letter"));
            assert!(message.contains("unknown option"), "{all:?}: {message}");
        }
    }

    #[test]
    fn refuses_an_option_with_its_value_missing_or_wrong() {
        for all in [
            args(&["C:", "--limit"]),
            args(&["C:", "--limit", "many"]),
            args(&["C:", "--seconds", "-1"]),
            args(&["C:", "--saved"]),
            args(&["C:", "--reader", "fast"]),
        ] {
            usage_message(parse_target(&all, "a drive letter"));
        }
    }

    #[test]
    fn needs_a_place() {
        let message = usage_message(parse_target(&args(&["--path"]), "a folder"));
        assert!(message.contains("needs a folder"), "{message}");
    }

    #[test]
    fn writes_numbers_and_sizes_for_people() {
        assert_eq!(group(0), "0");
        assert_eq!(group(999), "999");
        assert_eq!(group(1_234_567), "1,234,567");
        assert_eq!(file_size(0), "0 bytes");
        assert_eq!(file_size(1536), "1.5 KB");
        assert_eq!(file_size(250 * 1024 * 1024), "250 MB");
    }

    #[test]
    fn writes_dates_as_year_month_day() {
        assert_eq!(date(0), "1970-01-01");
        assert_eq!(date(951_782_400), "2000-02-29");
        assert_eq!(date(1_798_156_800), "2026-12-25");
        assert_eq!(date(u32::MAX), "2106-02-07");
    }
}
