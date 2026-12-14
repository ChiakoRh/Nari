// SPDX-License-Identifier: GPL-3.0-or-later

//! Playback queue on the Rust side.
//!
//! mpv has its own playlist, but shuffle, repeat and smart shuffle are library
//! policy, not player policy, so the order is decided here and only the
//! resulting paths reach mpv.

use rusqlite::params;

use crate::{db::now_secs, Database, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RepeatMode {
    #[default]
    Off,
    All,
    One,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueEntry {
    pub song_id: i64,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Queue {
    entries: Vec<QueueEntry>,
    unshuffled: Vec<QueueEntry>,
    position: usize,
    shuffled: bool,
    repeat: RepeatMode,
    queue_id: String,
}

impl Queue {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
            unshuffled: Vec::new(),
            position: 0,
            shuffled: false,
            repeat: RepeatMode::Off,
            queue_id: format!("q{}", now_secs()),
        }
    }

    pub fn entries(&self) -> &[QueueEntry] {
        &self.entries
    }

    pub fn position(&self) -> usize {
        self.position
    }

    pub fn is_shuffled(&self) -> bool {
        self.shuffled
    }

    /// Identifies this queue in `shuffle_history`, so a new queue starts with
    /// a clean smart-shuffle memory.
    pub fn id(&self) -> &str {
        &self.queue_id
    }

    pub fn repeat(&self) -> RepeatMode {
        self.repeat
    }

    pub fn set_repeat(&mut self, mode: RepeatMode) {
        self.repeat = mode;
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn current(&self) -> Option<&QueueEntry> {
        self.entries.get(self.position)
    }

    /// The entry that holds `path`, so the app can follow mpv when a track
    /// ends on its own.
    pub fn index_of(&self, path: &str) -> Option<usize> {
        self.entries.iter().position(|entry| entry.path == path)
    }

    pub fn set_position(&mut self, index: usize) {
        if index < self.entries.len() {
            self.position = index;
        }
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.unshuffled.clear();
        self.position = 0;
    }

    /// Replaces the queue and starts at `start`.
    pub fn load(&mut self, entries: Vec<QueueEntry>, start: usize) {
        self.unshuffled = entries.clone();
        self.shuffled = false;
        self.entries = entries;
        self.position = start.min(self.entries.len().saturating_sub(1));
        self.queue_id = format!("q{}", now_secs());
    }

    pub fn play_next(&mut self, entry: QueueEntry) {
        let at = (self.position + 1).min(self.entries.len());
        self.entries.insert(at, entry);
        if self.position >= at {
            self.position += 1;
        }
    }

    pub fn append(&mut self, entry: QueueEntry) {
        self.entries.push(entry);
    }

    pub fn remove(&mut self, index: usize) -> Option<QueueEntry> {
        if index >= self.entries.len() {
            return None;
        }
        let removed = self.entries.remove(index);
        if index < self.position {
            self.position = self.position.saturating_sub(1);
        } else if self.position >= self.entries.len() {
            self.position = self.entries.len().saturating_sub(1);
        }
        Some(removed)
    }

    /// Drag and drop in the queue page.
    pub fn move_entry(&mut self, from: usize, to: usize) {
        if from >= self.entries.len() || to >= self.entries.len() || from == to {
            return;
        }
        let entry = self.entries.remove(from);
        self.entries.insert(to, entry);
        // Reordering above the playing row shifts it down by one, and moving a
        // row up past it shifts it up; without this the position stays on the
        // old index and the queue plays the wrong track next.
        if self.position == from {
            self.position = to;
        } else if from < self.position && to >= self.position {
            self.position -= 1;
        } else if from > self.position && to <= self.position {
            self.position += 1;
        }
    }

    /// The next index to play, or `None` when the queue is over.
    pub fn next_index(&self) -> Option<usize> {
        if self.entries.is_empty() {
            return None;
        }
        let last = self.entries.len() - 1;
        if self.position < last {
            return Some(self.position + 1);
        }
        match self.repeat {
            RepeatMode::Off | RepeatMode::One => None,
            RepeatMode::All => Some(0),
        }
    }

    pub fn previous_index(&self) -> Option<usize> {
        if self.entries.is_empty() {
            return None;
        }
        if self.position > 0 {
            return Some(self.position - 1);
        }
        matches!(self.repeat, RepeatMode::All).then_some(self.entries.len() - 1)
    }

    /// Shuffles the rest of the queue and keeps the song that is playing in
    /// place, which is what listeners expect from a shuffle button mid-song.
    pub fn shuffle(&mut self) {
        if self.entries.is_empty() {
            return;
        }
        let current = self.entries.get(self.position).cloned();
        let mut rest: Vec<QueueEntry> = self
            .entries
            .iter()
            .enumerate()
            .filter(|(index, _)| *index != self.position)
            .map(|(_, entry)| entry.clone())
            .collect();
        shuffle_in_place(&mut rest);
        if let Some(current) = current {
            self.entries = std::iter::once(current).chain(rest).collect();
            self.position = 0;
        } else {
            self.entries = rest;
            self.position = 0;
        }
        self.shuffled = true;
    }

    /// Shuffle that follows a playlist given by `smart_order`: the current
    /// song stays in place and the rest takes the order it was handed.
    pub fn shuffle_with(&mut self, order: &[i64]) {
        if self.entries.is_empty() {
            return;
        }
        let current = self.entries.get(self.position).cloned();
        let mut rest: Vec<QueueEntry> = self
            .entries
            .iter()
            .enumerate()
            .filter(|(index, _)| *index != self.position)
            .map(|(_, entry)| entry.clone())
            .collect();
        let rank = |entry: &QueueEntry| {
            order
                .iter()
                .position(|id| *id == entry.song_id)
                .unwrap_or(usize::MAX)
        };
        rest.sort_by_key(rank);
        if let Some(current) = current {
            self.entries = std::iter::once(current).chain(rest).collect();
        } else {
            self.entries = rest;
        }
        self.position = 0;
        self.shuffled = true;
    }

    pub fn unshuffle(&mut self) {
        if self.unshuffled.is_empty() {
            return;
        }
        let current = self.current().map(|entry| entry.song_id);
        self.entries = self.unshuffled.clone();
        self.position = current
            .and_then(|id| self.entries.iter().position(|entry| entry.song_id == id))
            .unwrap_or(0);
        self.shuffled = false;
    }
}

impl Default for Queue {
    fn default() -> Self {
        Self::new()
    }
}

/// Fisher-Yates over an xorshift generator. `rand` would be another dependency
/// for one call, and shuffle quality here only has to be fair, not secure.
fn shuffle_in_place(entries: &mut [QueueEntry]) {
    // Seeding from seconds alone gave the same order twice when the button was
    // pressed again inside the same second, which read as "shuffle is broken".
    // A per-call counter and the clock in nanoseconds both move between two
    // presses.
    use std::sync::atomic::{AtomicU64, Ordering};
    static CALLS: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.subsec_nanos() as u64)
        .unwrap_or(0);
    let mut state = now_secs() as u64 ^ nanos ^ (CALLS.fetch_add(1, Ordering::Relaxed) << 32) | 1;
    for index in (1..entries.len()).rev() {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let pick = (state % (index as u64 + 1)) as usize;
        entries.swap(index, pick);
    }
}

/// The playlist moves that turn `from` into `to`, as `(from, to)` index
/// pairs. mpv can reorder its own playlist, which keeps the playing track
/// playing; reloading the list instead starts it again from zero. `None`
/// means the two orders are not the same set of songs, so a reload is the
/// only way.
pub fn reorder_moves(from: &[i64], to: &[i64]) -> Option<Vec<(usize, usize)>> {
    if from.len() != to.len() {
        return None;
    }
    let mut pending = from.to_vec();
    let mut sorted_from = pending.clone();
    sorted_from.sort_unstable();
    let mut sorted_to = to.to_vec();
    sorted_to.sort_unstable();
    if sorted_from != sorted_to {
        return None;
    }
    let mut moves = Vec::new();
    for (target, song) in to.iter().enumerate() {
        if pending[target] == *song {
            continue;
        }
        let at = pending[target..]
            .iter()
            .position(|id| id == song)
            .map(|offset| offset + target)?;
        pending.remove(at);
        pending.insert(target, *song);
        moves.push((at, target));
    }
    Some(moves)
}

/// Smart shuffle: drops songs the listener skipped recently or played minutes
/// ago, so a reshuffle does not repeat the last hour. Falls back to the full
/// set when everything is filtered out.
pub fn smart_order(db: &Database, song_ids: &[i64], queue_id: &str) -> Result<Vec<i64>> {
    // Every queue gets its own id, so the table would grow forever otherwise.
    db.conn.execute(
        "DELETE FROM shuffle_history WHERE played_at < ?1",
        params![now_secs() - 30 * 24 * 3600],
    )?;
    let mut fresh = Vec::new();
    let mut stale = Vec::new();
    for id in song_ids {
        let played: i64 = db.conn.query_row(
            "SELECT count(*) FROM shuffle_history WHERE queue_id = ?1 AND song_id = ?2",
            params![queue_id, id],
            |row| row.get(0),
        )?;
        if played == 0 {
            fresh.push(*id);
        } else {
            stale.push(*id);
        }
    }

    let mut entries: Vec<QueueEntry> = fresh
        .iter()
        .map(|id| QueueEntry {
            song_id: *id,
            path: String::new(),
        })
        .collect();
    shuffle_in_place(&mut entries);
    let mut order: Vec<i64> = entries.iter().map(|entry| entry.song_id).collect();
    order.extend(stale);
    Ok(order)
}

pub fn remember_played(db: &Database, queue_id: &str, song_id: i64) -> Result<()> {
    db.conn.execute(
        "INSERT OR REPLACE INTO shuffle_history (queue_id, song_id, played_at)
         VALUES (?1, ?2, ?3)",
        params![queue_id, song_id, now_secs()],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The reported defect: playback started on track 4, mpv moved on to 10,
    /// and next stepped to 5 because the queue never followed.
    #[test]
    fn position_follows_the_file_that_is_playing() {
        let mut queue = Queue::new();
        queue.load((1..=12).map(entry).collect(), 3);
        assert_eq!(queue.position(), 3);
        let path = entry(10).path;
        let index = queue.index_of(&path).expect("track 10 in the queue");
        queue.set_position(index);
        assert_eq!(queue.position(), 9);
        assert_eq!(queue.next_index(), Some(10));
        assert_eq!(queue.previous_index(), Some(8));
    }

    /// Smart shuffle hands over an order with the least recently played songs
    /// first; the queue has to follow it and keep the playing song at the top.
    #[test]
    fn shuffle_with_follows_the_handed_order() {
        let mut queue = Queue::new();
        queue.load((1..=5).map(entry).collect(), 2);
        queue.shuffle_with(&[4, 1, 5, 2]);
        let ids: Vec<i64> = queue.entries().iter().map(|entry| entry.song_id).collect();
        assert_eq!(ids, vec![3, 4, 1, 5, 2]);
        assert_eq!(queue.position(), 0);
        assert!(queue.is_shuffled());
    }

    #[test]
    fn an_unknown_path_leaves_the_position_alone() {
        let mut queue = Queue::new();
        queue.load((1..=3).map(entry).collect(), 1);
        assert_eq!(queue.index_of("9.flac"), None);
        assert_eq!(queue.position(), 1);
    }

    #[test]
    fn reorder_moves_turn_one_order_into_another() {
        assert_eq!(reorder_moves(&[1, 2, 3], &[1, 2, 3]), Some(vec![]));
        assert_eq!(reorder_moves(&[1, 2, 3], &[3, 1, 2]), Some(vec![(2, 0)]));
        assert_eq!(
            reorder_moves(&[1, 2, 3], &[2, 3, 1]),
            Some(vec![(1, 0), (2, 1)])
        );
        assert_eq!(reorder_moves(&[1, 2], &[1, 2, 3]), None);
        assert_eq!(reorder_moves(&[1, 2], &[1, 3]), None);
        // A song queued twice is the same set of entries, so it still moves.
        assert_eq!(reorder_moves(&[1, 1, 2], &[2, 1, 1]), Some(vec![(2, 0)]));
    }

    fn entry(id: i64) -> QueueEntry {
        QueueEntry {
            song_id: id,
            path: format!("{id}.flac"),
        }
    }

    #[test]
    fn next_stops_at_the_end_unless_repeating() {
        let mut queue = Queue::new();
        queue.load(vec![entry(1), entry(2)], 0);
        assert_eq!(queue.next_index(), Some(1));
        queue.position = 1;
        assert_eq!(queue.next_index(), None);
        queue.set_repeat(RepeatMode::All);
        assert_eq!(queue.next_index(), Some(0));
    }

    #[test]
    fn play_next_inserts_directly_after_current() {
        let mut queue = Queue::new();
        queue.load(vec![entry(1), entry(2), entry(3)], 0);
        queue.play_next(entry(9));
        let ids: Vec<i64> = queue.entries().iter().map(|entry| entry.song_id).collect();
        assert_eq!(ids, vec![1, 9, 2, 3]);
        assert_eq!(queue.position(), 0);
    }

    #[test]
    fn shuffle_keeps_the_current_song_first() {
        let mut queue = Queue::new();
        queue.load((1..=8).map(entry).collect(), 3);
        queue.shuffle();
        assert_eq!(queue.current().unwrap().song_id, 4);
        assert_eq!(queue.len(), 8);
    }

    #[test]
    fn removing_before_the_cursor_keeps_the_same_song() {
        let mut queue = Queue::new();
        queue.load(vec![entry(1), entry(2), entry(3)], 2);
        queue.remove(0);
        assert_eq!(queue.current().unwrap().song_id, 3);
    }

    #[test]
    fn moving_a_row_across_the_cursor_keeps_the_same_song() {
        let mut queue = Queue::new();
        queue.load(vec![entry(1), entry(2), entry(3)], 1);
        // Drag the first row below the playing one.
        queue.move_entry(0, 2);
        assert_eq!(queue.current().unwrap().song_id, 2);
        // And drag a later row above it.
        queue.move_entry(2, 0);
        assert_eq!(queue.current().unwrap().song_id, 2);
    }

    #[test]
    fn unshuffle_returns_to_the_original_order() {
        let mut queue = Queue::new();
        queue.load((1..=6).map(entry).collect(), 2);
        queue.shuffle();
        queue.unshuffle();
        let ids: Vec<i64> = queue.entries().iter().map(|entry| entry.song_id).collect();
        assert_eq!(ids, vec![1, 2, 3, 4, 5, 6]);
        assert_eq!(queue.current().unwrap().song_id, 3);
    }
}
