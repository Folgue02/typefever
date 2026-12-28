//! Races waiting to be uploaded: one JSON file each in
//! `<data dir>/uploads/<client race id>.json`.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::types::{RaceKind, RaceUpload};

/// A ranked race goes first for this many seconds: its match closes soon.
const URGENT: u64 = 180;

/// Beyond this the oldest go: a long time offline shouldn't fill the disk.
pub const MAX_WAITING: usize = 200;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Queued {
    /// Who raced: on a shared computer, one player's races are never sent
    /// from another's account.
    pub steam_id: u64,
    pub race: RaceUpload,
}

impl Queued {
    pub fn is_urgent(&self, now: u64) -> bool {
        self.race.kind == RaceKind::Ranked && now.abs_diff(self.race.timestamp) < URGENT
    }
}

fn path(dir: &Path, item: &Queued) -> PathBuf {
    dir.join(format!("{}.json", item.race.client_race_id))
}

pub fn write(dir: &Path, item: &Queued) -> std::io::Result<()> {
    crate::store::write(&path(dir, item), serde_json::to_string(item)?.as_bytes())
}

/// Deletes a player's waiting races from the disk.
pub fn clear(dir: &Path, steam_id: u64) {
    Queue::load(dir.to_path_buf()).clear(steam_id);
}

pub struct Queue {
    dir: PathBuf,
    items: VecDeque<Queued>,
}

impl Queue {
    /// Reads what's waiting, oldest race first. Unreadable files are left
    /// alone and skipped.
    pub fn load(dir: PathBuf) -> Self {
        let mut items: Vec<Queued> = std::fs::read_dir(&dir)
            .map(|entries| {
                entries
                    .filter_map(|e| Some(e.ok()?.path()))
                    .filter(|p| p.extension().is_some_and(|e| e == "json"))
                    .filter_map(|p| serde_json::from_str(&std::fs::read_to_string(p).ok()?).ok())
                    .collect()
            })
            .unwrap_or_default();
        items.sort_by_key(|q| q.race.timestamp);
        let mut queue = Self { dir, items: items.into() };
        queue.trim();
        queue
    }

    /// Adds a race already on disk (see `write`).
    pub fn add(&mut self, item: Queued) {
        // It may have been read from disk already, if the thread was starting.
        if self.items.iter().all(|q| q.race.client_race_id != item.race.client_race_id) {
            self.items.push_back(item);
            self.trim();
        }
    }

    fn trim(&mut self) {
        while self.items.len() > MAX_WAITING {
            if let Some(old) = self.items.pop_front() {
                self.delete_file(&old);
            }
        }
    }

    /// The next race of this player to send.
    pub fn next(&self, steam_id: u64, now: u64) -> Option<&Queued> {
        let mut mine = self.items.iter().filter(|q| q.steam_id == steam_id);
        mine.clone().find(|q| q.is_urgent(now)).or_else(|| mine.next())
    }

    fn position(&self, id: &str) -> Option<usize> {
        self.items.iter().position(|q| q.race.client_race_id == id)
    }

    /// Done with this race.
    pub fn remove(&mut self, id: &str) {
        if let Some(item) = self.position(id).and_then(|i| self.items.remove(i)) {
            self.delete_file(&item);
        }
    }

    /// Drops everything this player has waiting.
    pub fn clear(&mut self, steam_id: u64) {
        let (theirs, others) = std::mem::take(&mut self.items).into_iter().partition(|q| q.steam_id == steam_id);
        self.items = others;
        let theirs: VecDeque<Queued> = theirs;
        for item in &theirs {
            self.delete_file(item);
        }
    }

    /// Tries the others first: one race the server chokes on mustn't hold up
    /// the rest.
    pub fn move_to_back(&mut self, id: &str) {
        if let Some(item) = self.position(id).and_then(|i| self.items.remove(i)) {
            self.items.push_back(item);
        }
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    fn delete_file(&self, item: &Queued) {
        let _ = std::fs::remove_file(path(&self.dir, item));
    }
}
