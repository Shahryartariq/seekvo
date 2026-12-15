//! Keeping an index in step with a drive's records, one record at a time.
//!
//! [`build_index`](crate::ntfs::build_index) turns all of a drive's records
//! into an index in most of a second. When a handful of files change, the
//! [`Mirror`] changes only their entries instead:
//!
//! - A file that was written to keeps its entry; only its size and time
//!   change.
//! - A file or folder that was created, renamed or moved gets a new entry,
//!   and its old entry is taken out. A folder's contents follow it to the
//!   new entry in one pass over the index.
//! - A row whose folder is not in the index waits until that folder
//!   appears, as a full build would leave it out until then.
//!
//! The result is the same index a full build would give, apart from the
//! order of entries with equal scores. Anything this module does not
//! expect, such as a folder that disappears while it still holds files,
//! asks for a full build instead of guessing. The tests check both against
//! each other after thousands of random changes.

use std::collections::{BTreeSet, HashMap};

use crate::index::{BuildError, EntryId, Index, Kind};
use crate::ntfs::{
    FIRST_ORDINARY_RECORD, RECORD_NUMBER_MASK, ROOT_RECORD, RecordRow, VolumeRecords, VolumeStats,
    build_index_mapped,
};

const NO_ENTRY: EntryId = EntryId::MAX;

/// Record numbers below this are looked up in a plain list; above it, in a
/// map. Real drives stay far below it; a damaged record number cannot make
/// the list huge.
const LISTED_RECORDS: u64 = 1 << 25;

/// Build afresh once this many entries have been taken out, to free their
/// memory, unless it is less than an eighth of the index.
pub(crate) const REBUILD_AFTER_REMOVED: usize = 65_536;

/// What [`Mirror::apply`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Applied {
    /// The index is up to date.
    InPlace,
    /// The index could not be brought up to date in place and must be
    /// built afresh. It must not be searched until then.
    NeedsBuild,
}

/// Whether a folder can go into a given parent.
enum Fits {
    Yes,
    /// It would end up inside itself, or inside a folder that is gone.
    No,
    /// Not yet known: the way up passes a folder that is being replaced in
    /// this round and has not been placed yet.
    Later,
}

/// One row to place in the index.
struct Pending {
    record: u64,
    parent: u64,
    name: String,
    is_dir: bool,
    size: u64,
    modified: u32,
}

impl Pending {
    fn from_row(row: &RecordRow<'_>) -> Self {
        Pending {
            record: row.record,
            parent: row.parent,
            name: row.name.to_owned(),
            is_dir: row.is_dir,
            size: row.size,
            modified: row.modified,
        }
    }
}

/// An index of a drive, and what it needs to take in changes record by
/// record.
pub(crate) struct Mirror {
    index: Index,
    files: usize,
    dirs: usize,
    /// For record numbers below [`LISTED_RECORDS`]: the record's first
    /// entry, or [`NO_ENTRY`].
    first: Vec<EntryId>,
    /// Records at or above [`LISTED_RECORDS`]: their first entry.
    first_far: HashMap<u64, EntryId>,
    /// Further entries of files with more than one name.
    more: HashMap<u64, Vec<EntryId>>,
    /// Rows left out because their folder is not in the index: folder
    /// record to the records with a row in it, once per row.
    waiting: HashMap<u64, Vec<u64>>,
    /// The same, the other way round: record to the folders it waits in.
    waiting_in: HashMap<u64, Vec<u64>>,
    waiting_rows: usize,
}

impl Mirror {
    /// Build the index from all records.
    pub(crate) fn build(root_name: &str, records: &VolumeRecords) -> Result<Self, BuildError> {
        let highest = records.highest_record().unwrap_or(0);
        let listed = (highest.min(LISTED_RECORDS - 1) + 1) as usize;
        let mut first = vec![NO_ENTRY; listed];
        let mut first_far = HashMap::new();
        let mut more: HashMap<u64, Vec<EntryId>> = HashMap::new();
        let mut waiting: HashMap<u64, Vec<u64>> = HashMap::new();
        let mut waiting_in: HashMap<u64, Vec<u64>> = HashMap::new();
        let mut waiting_rows = 0usize;

        let (index, stats) = build_index_mapped(
            root_name,
            records,
            |record, entry| {
                let slot = if record < LISTED_RECORDS {
                    &mut first[record as usize]
                } else {
                    first_far.entry(record).or_insert(NO_ENTRY)
                };
                if *slot == NO_ENTRY {
                    *slot = entry;
                } else {
                    more.entry(record).or_default().push(entry);
                }
            },
            |folder, record| {
                waiting.entry(folder).or_default().push(record);
                waiting_in.entry(record).or_default().push(folder);
                waiting_rows += 1;
            },
        )?;
        Ok(Mirror {
            index,
            files: stats.files,
            dirs: stats.dirs,
            first,
            first_far,
            more,
            waiting,
            waiting_in,
            waiting_rows,
        })
    }

    pub(crate) fn index(&self) -> &Index {
        &self.index
    }

    /// Counts as a full build would give them.
    pub(crate) fn stats(&self, records: &VolumeRecords) -> VolumeStats {
        VolumeStats {
            files: self.files,
            dirs: self.dirs,
            system: (0..FIRST_ORDINARY_RECORD)
                .map(|record| records.rows_for(record).len())
                .sum(),
            unreachable: self.waiting_rows,
        }
    }

    fn entries_of(&self, record: u64) -> Vec<EntryId> {
        let first = if record < LISTED_RECORDS {
            self.first.get(record as usize).copied()
        } else {
            self.first_far.get(&record).copied()
        };
        let mut entries: Vec<EntryId> = first.filter(|&e| e != NO_ENTRY).into_iter().collect();
        if let Some(more) = self.more.get(&record) {
            entries.extend(more);
        }
        entries
    }

    fn note_entry(&mut self, record: u64, entry: EntryId) {
        let slot = if record < LISTED_RECORDS {
            let i = record as usize;
            if self.first.len() <= i {
                self.first.resize(i + 1, NO_ENTRY);
            }
            &mut self.first[i]
        } else {
            self.first_far.entry(record).or_insert(NO_ENTRY)
        };
        if *slot == NO_ENTRY {
            *slot = entry;
        } else {
            self.more.entry(record).or_default().push(entry);
        }
    }

    fn forget_entries(&mut self, record: u64) {
        if record < LISTED_RECORDS {
            if let Some(slot) = self.first.get_mut(record as usize) {
                *slot = NO_ENTRY;
            }
        } else {
            self.first_far.remove(&record);
        }
        self.more.remove(&record);
    }

    /// The entry of a folder record, if that folder is in the index.
    fn folder_entry(&self, record: u64) -> Option<EntryId> {
        if record == ROOT_RECORD {
            return Some(0);
        }
        self.entries_of(record)
            .into_iter()
            .find(|&entry| self.index.kind(entry) == Some(Kind::Dir))
    }

    fn wait(&mut self, folder: u64, record: u64) {
        self.waiting.entry(folder).or_default().push(record);
        self.waiting_in.entry(record).or_default().push(folder);
        self.waiting_rows += 1;
    }

    /// Stop waiting for every row of `record`; it is about to be looked at
    /// afresh.
    fn stop_waiting(&mut self, record: u64) {
        let Some(folders) = self.waiting_in.remove(&record) else {
            return;
        };
        let mut folders = folders;
        folders.sort_unstable();
        folders.dedup();
        for folder in folders {
            if let Some(records) = self.waiting.get_mut(&folder) {
                let before = records.len();
                records.retain(|&waiting| waiting != record);
                self.waiting_rows -= before - records.len();
                if records.is_empty() {
                    self.waiting.remove(&folder);
                }
            }
        }
    }

    /// The rows waiting for `folder`, which is now in the index.
    fn waiting_for(&mut self, folder: u64, records: &VolumeRecords) -> Vec<Pending> {
        let Some(mut waiting) = self.waiting.remove(&folder) else {
            return Vec::new();
        };
        self.waiting_rows -= waiting.len();
        waiting.sort_unstable();
        waiting.dedup();
        let mut rows = Vec::new();
        for record in waiting {
            if let Some(folders) = self.waiting_in.get_mut(&record) {
                folders.retain(|&f| f != folder);
                if folders.is_empty() {
                    self.waiting_in.remove(&record);
                }
            }
            rows.extend(
                records
                    .rows_for(record)
                    .iter()
                    .filter(|row| row.parent == folder)
                    .map(Pending::from_row),
            );
        }
        rows
    }

    /// Whether the entries of `record` are exactly its current rows: the
    /// same names in the same folders, and still a file or still a folder.
    fn same_place(&self, entries: &[EntryId], rows: &[RecordRow<'_>]) -> bool {
        if entries.len() != rows.len() {
            return false;
        }
        let mut was: Vec<(EntryId, bool, &str)> = Vec::with_capacity(entries.len());
        for &entry in entries {
            let (Some(name), Some(kind)) = (self.index.name(entry), self.index.kind(entry)) else {
                return false;
            };
            let parent = self.index.parent(entry).unwrap_or(NO_ENTRY);
            was.push((parent, kind == Kind::Dir, name));
        }
        let mut now: Vec<(EntryId, bool, &str)> = Vec::with_capacity(rows.len());
        for row in rows {
            let Some(parent) = self.folder_entry(row.parent) else {
                return false;
            };
            now.push((parent, row.is_dir, row.name));
        }
        was.sort_unstable();
        now.sort_unstable();
        was == now
    }

    /// Whether a folder whose previous entry is `old` can go into
    /// `parent`: not if `parent` is `old` or inside it. Folders replaced in
    /// this round are followed to their new entries.
    fn fits(
        &self,
        parent: EntryId,
        old: EntryId,
        moved: &HashMap<EntryId, EntryId>,
        being_replaced: &HashMap<u64, (EntryId, u8)>,
    ) -> Fits {
        let mut at = parent;
        for _ in 0..=self.index.len() {
            if at == old {
                return Fits::No;
            }
            if self.index.is_removed(at) {
                if let Some(&to) = moved.get(&at) {
                    at = to;
                    continue;
                }
                if being_replaced.values().any(|&(entry, _)| entry == at) {
                    return Fits::Later;
                }
                // Inside a folder that is gone: a full build sorts this
                // out.
                return Fits::No;
            }
            match self.index.parent_of_any(at) {
                Some(up) => at = up,
                None => return Fits::Yes,
            }
        }
        Fits::No
    }

    /// Bring the index up to date with `records` for every record number
    /// in `changed`, whose rows have just been replaced. Asks for a full
    /// build once `rebuild_after` entries have been taken out, and an
    /// eighth of the index at least, to free their memory.
    pub(crate) fn apply(
        &mut self,
        records: &VolumeRecords,
        changed: &BTreeSet<u64>,
        rebuild_after: usize,
    ) -> Applied {
        match self.try_apply(records, changed) {
            Ok(true) => {}
            Ok(false) | Err(_) => return Applied::NeedsBuild,
        }
        let removed = self.index.removed_count();
        if removed >= rebuild_after.max(self.index.count() / 8) {
            return Applied::NeedsBuild;
        }
        Applied::InPlace
    }

    /// Returns `Ok(false)` when the index needs a full build.
    fn try_apply(
        &mut self,
        records: &VolumeRecords,
        changed: &BTreeSet<u64>,
    ) -> Result<bool, BuildError> {
        // Folder record to its entry and depth before this round.
        let mut replaced_folders: HashMap<u64, (EntryId, u8)> = HashMap::new();
        let mut folder_taken_out = false;
        let mut pending: Vec<Pending> = Vec::new();

        for &record in changed {
            let record = record & RECORD_NUMBER_MASK;
            if record < FIRST_ORDINARY_RECORD {
                continue;
            }
            self.stop_waiting(record);
            let rows = records.rows_for(record);
            if rows.iter().filter(|row| row.is_dir).count() > 1 {
                // A folder with two names; only damaged data has one.
                return Ok(false);
            }
            let entries = self.entries_of(record);
            if !entries.is_empty() && self.same_place(&entries, &rows) {
                // Written to, or its time changed: nothing moves.
                for &entry in &entries {
                    self.index
                        .update_entry(entry, rows[0].size, rows[0].modified);
                }
                continue;
            }
            for &entry in &entries {
                if self.index.kind(entry) == Some(Kind::Dir) {
                    let depth = self.index.depth(entry).unwrap_or(0);
                    replaced_folders.insert(record, (entry, depth));
                    folder_taken_out = true;
                    self.dirs -= 1;
                } else {
                    self.files -= 1;
                }
                self.index.remove_entry(entry);
            }
            self.forget_entries(record);
            pending.extend(rows.iter().map(Pending::from_row));
        }

        // Place rows whose folder is in the index; the others wait for a
        // later round, in case their folder is placed in this one.
        let mut moved: HashMap<EntryId, EntryId> = HashMap::new();
        let mut depth_changed = false;
        loop {
            let mut placed_any = false;
            let mut still: Vec<Pending> = Vec::new();
            for row in std::mem::take(&mut pending) {
                let Some(parent) = self.folder_entry(row.parent) else {
                    still.push(row);
                    continue;
                };
                let old = replaced_folders.get(&row.record).copied();
                if row.is_dir {
                    if let Some((old_entry, _)) = old {
                        match self.fits(parent, old_entry, &moved, &replaced_folders) {
                            Fits::Yes => {}
                            Fits::No => return Ok(false),
                            Fits::Later => {
                                still.push(row);
                                continue;
                            }
                        }
                    }
                    if self.folder_entry(row.record).is_some() {
                        // Already placed through another row.
                        return Ok(false);
                    }
                }
                let kind = if row.is_dir { Kind::Dir } else { Kind::File };
                let entry =
                    self.index
                        .add_entry(parent, &row.name, kind, row.size, row.modified)?;
                self.note_entry(row.record, entry);
                placed_any = true;
                if row.is_dir {
                    self.dirs += 1;
                    if let Some((old_entry, old_depth)) = old {
                        moved.insert(old_entry, entry);
                        depth_changed |= self.index.depth(entry) != Some(old_depth);
                    }
                    still.extend(self.waiting_for(row.record, records));
                } else {
                    self.files += 1;
                }
            }
            pending = still;
            if !placed_any || pending.is_empty() {
                break;
            }
        }
        for row in pending {
            self.wait(row.parent, row.record);
        }

        if folder_taken_out && !self.index.move_children(&moved) {
            // A folder went while it still held entries that are not in
            // this round. A full build leaves those out; so must we.
            return Ok(false);
        }
        if depth_changed {
            self.index.recompute_depths();
        }
        Ok(true)
    }
}
