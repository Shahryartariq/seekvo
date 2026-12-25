# Seekvo engine

The file index and search engine behind Seekvo, written in Rust. This is the first piece of the
app itself.

## What works today

- **An in-memory index** of files and folders: name, parent folder, size and extension.
- **Search** across that index: several words in any order, any letter case, and an `ext:` filter.
- **Ranked results.** The most likely file comes first: a name that is the word you typed beats a
  name that merely contains it, and among equals the file changed most recently wins.
- **A whole-drive reader for NTFS.** It reads the drive's file table directly instead of walking
  folders, and gets every file's size and every name of a hard-linked file. On a real Windows
  drive with 1.4 million files and folders the first read took 9 to 15 seconds in twelve runs
  out of thirteen.
- **Following changes.** After the first read the index follows the drive's change journal. A
  file that is created, renamed, moved, resized or deleted is in the index at the next poll.
  Only the entries that changed are touched, so this takes well under a millisecond for most
  changes, with no rescan and no rebuild.
- **A saved index.** The index can be written to a file. The next start loads it and catches up
  from the change journal instead of reading the drive: about a second on the same drive.
- **An image reader.** The same code indexes an NTFS volume saved as an image file, on any
  system.
- **A folder scanner** that fills the index by walking a folder. It runs on Windows, macOS and
  Linux and needs no special rights.
- **A command-line tool** to try all of this and to run the benchmark.

Not built yet: the app itself (a window to search from) and folder sizes for the disk map.

## Try it

You need Rust 1.88 or newer.

```bash
cd engine

# Index the whole C: drive, then search it.
# Windows only, from an administrator terminal.
cargo run --release -- drive C invoice 2026

# Index C:, then keep the index current and repeat the search whenever a file changes.
# With --saved, the next start loads the index from that file instead of reading the drive.
cargo run --release -- watch C invoice 2026 --saved c-drive.seekvo

# Index one folder, then search it. Works anywhere, no administrator needed.
cargo run --release -- scan C:\Users\you\Documents report ext:pdf

# Index an NTFS volume saved as an image file. Works anywhere.
cargo run --release -- image disk.img report ext:pdf

# Time searches on a made-up drive with a million files
cargo run --release -- bench
```

A drive letter must be A to Z, and an option the tool does not know (anything else starting
with `--`) is refused with the usage text rather than searched for.

Reading a drive's file table is something Windows only allows administrators to do. The tool
only reads the drive. The one thing it writes is the saved index, and only to the file you name.

## How a search matches

- Every word must appear somewhere in the path. `invoice 2026` finds `invoice-march.pdf` inside a
  folder called `2026`.
- At least one word must appear in the entry's own name. Searching `photos` returns the `Photos`
  folder, not the 40,000 pictures inside it. Pass `--path` to get everything inside as well.
- `ext:pdf` keeps only files with that extension.

## How results are ordered

A search can match thousands of files, and only the first screen gets read. Results are ordered
by four things, the first outweighing all the others together:

1. **How well each word fits the name.** A name is made of words, split at `-`, `_`, `.`, spaces
   and wherever letters meet digits. For the search `report`:

   | The word is | Example | Points |
   | --- | --- | ---: |
   | a whole word at the start of the name | `report-2026.pdf` | 12 |
   | a whole word elsewhere | `annual report.pdf` | 10 |
   | the start of the name | `reporting.pdf` | 8 |
   | the start of a word | `annual-reporting.pdf` | 6 |
   | the end of a word | `prereport.pdf` | 4 |
   | inside a word | `prereporting.pdf` | 3 |

   Points add up over the words searched for. A word found only in a folder name adds none, so
   `invoice 2026` puts `invoice-2026.pdf` above an `invoice.pdf` that sits in a folder called
   `2026`.
2. **How much of the name the words account for.** `invoice.pdf` comes before
   `invoice-march-2026-final-v2.pdf`.
3. **How recently the file changed**, in steps: the last day, week, month, year, three years.
   "Recent" is counted from the newest file on the drive, so the order does not depend on the
   clock.
4. **How near the top of the drive it is.** A `readme.md` in a project folder comes before one
   twenty folders down.

A search by extension alone (`ext:pdf`) has no words to fit, so it lists the most recently
changed files first.

On the test drive, `system32` matches 629 files and folders, and `C:\Windows\System32` comes
first.

The fast ranking in `src/index.rs` is checked against a second, slow one written from this
description, on a few thousand files and many searches. The two must agree on every result and
on the order.

## How it is built

A million files stored as a million small objects means a million places in memory to visit.
Seekvo stores them the other way round:

- **One array per field.** Parents, sizes and extensions each sit in their own flat array, so a
  search reads memory front to back.
- **All names in one buffer.** Every lowercase name sits end to end with a zero byte between
  names. Finding a word is one substring search over that buffer, using the SIMD search from the
  `memchr` crate. After a hit the search jumps to the next name.
- **Parents before children.** A folder is always stored before what it contains. So one forward
  pass is enough to carry "this folder's name matched" down to everything inside it, with no
  recursion and no path strings built during the search.

The code is in `src/index.rs`. A test checks the fast search against a slow, obvious one on a
few thousand files and many queries.

### Reading a whole drive

NTFS keeps one fixed-size record per file in its Master File Table, and the table is itself a
file on the drive. `src/mft.rs` reads it without going through the file system:

1. The drive's first sector says where the table starts and how big a record is.
2. The table's own first record lists the stretches of the drive it is stored in. On a
   fragmented drive that list continues in further records, which the reader follows.
3. Each record is checked (NTFS marks the end of every 512 bytes so a half-written record can be
   told apart) and then read for its names, its parent folder, the size of its data and when
   it was last changed.

The records come out in table order, each naming its parent by number. `src/ntfs.rs` sorts them
by parent and walks down from the top folder, so parents land in the index before their
children.

Everything read from the drive is treated as untrusted. A record that fails its check is
skipped and counted. The tests run the reader on the file table of a real volume (formatted
with `mkntfs`, filled through `ntfs-3g`; see `tests/fixtures/`), on a hand-made volume for cases
a healthy one does not have, and on the real table with random bytes flipped, 400 times over,
to check that damage produces an error or a shorter listing and never a crash. On Windows a
further test reads the real system drive and compares file sizes and times of last change
with what Windows reports.

`--reader records` uses the earlier method, which asks Windows for a summary of each record
(`FSCTL_ENUM_USN_DATA`). It has no sizes and one name per file.

### Staying current

NTFS writes a line to its change journal every time a file is created, renamed, moved, written
to or deleted. `src/live.rs` reads the journal from where it last stopped. That costs almost
nothing when nothing happened, however large the drive is.

The journal says which records changed. For each one the engine asks Windows for the record as
it is now (`FSCTL_GET_NTFS_FILE_RECORD`) and replaces what it knew about that file. It does not
try to replay "this was a rename, that was a delete". One step covers a new file, a new name, a
move, a second name, a new size and a delete, and a journal line that is read twice does no
harm. Renaming a folder touches one record; everything inside follows because children point
to their folder by number.

### Updating the index in place

`src/mirror.rs` turns each changed record into changed index entries, instead of building the
index again (which takes most of a second on a big drive):

- A file that was written to keeps its entry. Only its size and time change.
- A file or folder that was created, renamed or moved gets a new entry, and its old entry is
  taken out. When a folder is renamed or moved, what is inside it follows in one pass over the
  index.
- A file whose folder is not in the index yet waits until the folder appears, which is what a
  full build would do too.
- Anything it does not expect, such as a folder that disappears while it still holds files,
  makes it build the index afresh instead of guessing.

The search used to rely on every folder coming before its contents in the index. A file moved
into a new folder now comes before that folder, so the search walks up from such a file once
per search and keeps the answer.

Entries that were taken out stay in memory until an eighth of the index, and at least 65,536
entries, has been taken out. Then the index is built afresh to free them.

To test this, a model of a small drive makes thousands of random changes the way NTFS allows:
files and folders are created, renamed, moved, resized, linked under a second name and deleted,
and record numbers are reused. After every poll, the index updated in place must be the same as
a full build of the same records, down to the score of every search result. The test was also
checked against three deliberate mistakes in the code; it caught each one.

### The first read

The first read has a gap of its own: the table is read below the file system, so a file saved
a few seconds earlier may not be in the table on disk yet. To close it, every record the
journal mentions from two minutes before the read began is looked at again once the read is
done.

### Starting without reading the drive

`src/snapshot.rs` writes the records to a file together with the place in the journal they are
current to. The next start loads the file and reads the journal from that place, which brings
in everything that happened while nothing was watching.

The saved file is used only when it can be trusted. It carries a check value, the drive's serial
number and the journal's id. If the file is missing, cut short, changed, from another drive, or
older than the journal goes back, the drive is read in full instead. The tests cut the file at
every length and change every byte to make sure each case is refused.

The tests for all of this run on any system against a made-up drive and journal. On Windows, CI
does it for real: it changes files on the runner's system drive (create, grow, rename, move,
rename the folder, add a second name, delete) and checks the index after each step, then stops
watching, changes more files, and starts again from the saved index.

Things to know:

- Most changes take microseconds. Renaming or moving a folder, or deleting the newest file on
  the drive, costs one pass over the index: 1 to 12 ms on a made-up drive of 1.1 million
  entries (see the benchmark below).
- If a change cannot be made in place, the index is built afresh: 0.7 to 1.0 s on the test
  drive. None of the CI runs so far needed it.
- A drive changed by another system that does not write the journal (Linux writing to an NTFS
  drive, for example) will have changes the saved index does not know about.
- Windows keeps a limited amount of journal. After a long time away on a busy drive the journal
  no longer goes back far enough, and the start falls back to a full read.

## Benchmark

### A real drive

Measured in CI on GitHub's hosted Windows runner (release build), on its C: drive: NTFS, about
1.2 million file names and 208,500 folders. Each run is on a separate machine.

Reading the whole drive (`drive C`), thirteen runs:

| | First read | Read again |
| --- | ---: | ---: |
| Reading the file table off the drive | 8.3 to 14.2 s in twelve runs, 3.4 s in one | 3.2 to 5.8 s |
| Arranging the records into the index | 0.7 to 1.0 s | 0.7 to 1.0 s |
| **Total** | **9.0 to 15.0 s** in twelve runs, 4.3 s in one | **4.0 to 6.5 s** |

The one fast first read was as quick as a second read, so that runner had most likely read
the table before the test began. The index holds 111 MB of memory, and a ranked search for
`system32` (629 matches) took 5 to 8 ms.

Following changes and starting from a saved index (`watch C --saved`). The machines differ in
speed, so these are ranges:

| | |
| --- | ---: |
| Taking in 2 to 13 changed files, index included (one run, eight polls) | 0.1 to 4.4 ms, and 22 ms once |
| Before in-place updates: rebuilding the whole index after each change | 0.7 to 1.0 s |
| Saving the index (a 75 MB file) | 0.14 to 0.37 s |
| Starting from the saved index, catching up included | 0.8 to 1.2 s in every start so far |

The eight polls were a new file, its rename, a move into a new folder, a rename of that folder,
and deleting it all, while the rest of Windows went on with its own changes. The 22 ms was the
first poll, with 13 changes; renaming the folder took 1.7 ms.

The start from the saved index was timed right after the file was written, so Windows still had
it in memory, and only a few files had changed in between. A start after a restart, or after a
day of changes, has not been measured.

The runner's drive is a cloud virtual disk, and the table on it is about 1.4 GB. None of this
has been measured on a PC with a local SSD yet. The earlier reader (`--reader records`) took 36
to 42 seconds when it was the first thing to read the same drive, and 2.9 to 3.5 seconds once
Windows had the table in memory.

Every pull request repeats these steps, and the result lines are attached to the CI run as
notices.

### A made-up drive

`cargo run --release -- bench` on a 2-core cloud VM (Intel Xeon, 2.1 GHz), one thread. Every
search is ranked and returns the best 50.

A made-up drive with 1,117,955 entries, 58 MB of memory, built in about 0.2 s.

| Search | Matches | Median | Slowest of 30 |
| --- | ---: | ---: | ---: |
| `invoice` | 40,404 | 5.1 ms | 9.6 ms |
| `invoice march 2026` | 125 | 10.0 ms | 11.8 ms |
| `react index` | 3,368 | 7.3 ms | 9.3 ms |
| `node_modules react --path` | 10,104 | 6.7 ms | 7.5 ms |
| `ext:jpg` | 673,400 | 3.6 ms | 4.2 ms |
| `img_10 hunza` | 1,450 | 6.8 ms | 12.1 ms |
| `statement ext:pdf` | 40,404 | 4.8 ms | 5.3 ms |
| `e` | 368,437 | 11.7 ms | 12.5 ms |
| `zzzz` | 0 | 2.7 ms | 4.6 ms |

What ranking costs, measured against the unranked search on the same machine: most searches are
within a tenth of what they took before. The two with the most matches pay more: `ext:jpg` went
from 1.2 to 3.6 ms, and the single letter `e` from 5.7 to 11.7 ms.

Changes made in place on the same made-up drive, 50 of each. This was measured on a later day on
the same kind of VM, which ran the same searches 1.5 to 2 times slower that day, so compare
these rows with each other rather than with the searches above:

| Change | Median | Slowest of 50 |
| --- | ---: | ---: |
| Save a file (new size and time) | 0.000 ms | 0.001 ms |
| Add a file | 0.000 ms | 5.9 ms |
| Rename a file | 0.001 ms | 0.010 ms |
| Delete the newest file | 1.4 ms | 2.9 ms |
| Rename a folder | 1.2 ms | 1.6 ms |
| Move a folder one level deeper | 8.2 ms | 11.9 ms |

Adding a file is slow only when the index has to grow its storage, which it does a sixteenth
at a time. Deleting the newest file means finding the newest time again, which is one pass.
Renaming a folder moves its contents in one pass, and moving it deeper also works out every
entry's depth again.

Your machine will give different numbers.

## Checks

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

`cargo test` also runs the command-line tool itself (`tests/cli.rs`): the usage text, wrong
command lines, scanning a folder, reading the test NTFS image and a short benchmark.

## What comes next

1. The app window: a search box and results list on top of this engine.
2. Add up folder sizes, which the disk map needs.
3. Measure all of it on a PC with a local SSD.
