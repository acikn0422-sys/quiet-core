//! Pure ordering policy. No decoder, output stream, filesystem or IPC.
use crate::models::queue::{QueueEntry, QueueEntryId, QueueStatus, RepeatMode};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_ENTRY: AtomicU64 = AtomicU64::new(1);

#[derive(Clone)]
pub struct PlaybackQueue {
    pub entries: Vec<QueueEntry>,
    pub playback_order: Vec<QueueEntryId>,
    pub current_entry: Option<QueueEntryId>,
    pub history: Vec<QueueEntryId>,
    pub history_cursor: Option<usize>,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    pub revision: u64,
    // Forward frontier is independent of the history cursor and current selection.
    order_cursor: Option<usize>,
    rng: SeededRng,
}

#[derive(Clone, Debug)]
pub struct Candidate {
    pub id: QueueEntryId,
    history_index: Option<usize>,
    replay: bool,
}

impl Default for PlaybackQueue {
    fn default() -> Self {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(1, |t| t.as_nanos() as u64);
        Self::with_seed(seed)
    }
}
impl PlaybackQueue {
    pub fn with_seed(seed: u64) -> Self {
        Self {
            entries: vec![],
            playback_order: vec![],
            current_entry: None,
            history: vec![],
            history_cursor: None,
            shuffle: false,
            repeat: RepeatMode::Off,
            revision: 0,
            order_cursor: None,
            rng: SeededRng(seed),
        }
    }
    fn changed(&mut self) {
        self.revision = self.revision.saturating_add(1);
    }
    pub fn entry(&self, id: &str) -> Result<&QueueEntry, String> {
        self.entries
            .iter()
            .find(|e| e.id == id)
            .ok_or_else(|| "Queue entry no longer exists.".to_owned())
    }
    pub fn append(&mut self, paths: Vec<String>) {
        let mut ids = vec![];
        for path in paths {
            let id = format!("q-{:016x}", NEXT_ENTRY.fetch_add(1, Ordering::Relaxed));
            let display_name = std::path::Path::new(&path)
                .file_name()
                .map_or_else(|| path.clone(), |s| s.to_string_lossy().into_owned());
            ids.push(id.clone());
            self.entries.push(QueueEntry {
                id,
                path,
                display_name,
                library: None,
            });
        }
        if ids.is_empty() {
            return;
        }
        if self.shuffle {
            self.rng.shuffle(&mut ids);
        }
        self.playback_order.extend(ids);
        self.changed();
    }
    pub fn replace(&mut self, paths: Vec<String>) {
        self.clear();
        self.append(paths);
    }
    pub fn clear(&mut self) {
        self.entries.clear();
        self.playback_order.clear();
        self.history.clear();
        self.current_entry = None;
        self.order_cursor = None;
        self.history_cursor = None;
        self.changed();
    }
    pub fn remove(&mut self, id: &str) -> Result<bool, String> {
        self.entry(id)?;
        let current = self.current_entry.as_deref() == Some(id);
        self.entries.retain(|e| e.id != id);
        if let Some(index) = self.playback_order.iter().position(|e| e == id) {
            self.playback_order.remove(index);
            if let Some(cursor) = self.order_cursor {
                if index <= cursor {
                    self.order_cursor = cursor.checked_sub(1);
                }
            }
        }
        let old_cursor = self.history_cursor;
        let kept_before = old_cursor.map(|c| {
            self.history[..=c]
                .iter()
                .filter(|e| e.as_str() != id)
                .count()
        });
        self.history.retain(|e| e != id);
        self.history_cursor = kept_before.and_then(|n| n.checked_sub(1));
        if current {
            self.current_entry = None;
        }
        self.changed();
        Ok(current)
    }
    pub fn move_entry(&mut self, id: &str, index: usize) -> Result<(), String> {
        self.entry(id)?;
        if index >= self.entries.len() {
            return Err("Queue position is out of range.".to_owned());
        }
        let old = self.entries.iter().position(|e| e.id == id).unwrap();
        if old == index {
            return Ok(());
        }
        let entry = self.entries.remove(old);
        self.entries.insert(index, entry);
        if !self.shuffle {
            let frontier = self
                .order_cursor
                .and_then(|c| self.playback_order.get(c))
                .cloned();
            self.playback_order = self.entries.iter().map(|e| e.id.clone()).collect();
            self.order_cursor =
                frontier.and_then(|id| self.playback_order.iter().position(|e| *e == id));
        }
        self.changed();
        Ok(())
    }
    /// Explicit priority may replay an already visited entry. It never changes display order.
    pub fn play_next(&mut self, id: &str) -> Result<(), String> {
        self.entry(id)?;
        if self.current_entry.as_deref() == Some(id) {
            return Err("This entry is already selected; use Play to restart it.".to_owned());
        }
        if let Some(c) = self.history_cursor {
            self.history.truncate(c + 1);
        }
        self.playback_order.retain(|e| e != id);
        self.order_cursor = self
            .current_entry
            .as_ref()
            .and_then(|c| self.playback_order.iter().position(|e| e == c));
        let index = self.order_cursor.map_or(0, |c| c + 1);
        self.playback_order.insert(index, id.to_owned());
        self.changed();
        Ok(())
    }
    pub fn select(&mut self, id: &str) -> Result<Candidate, String> {
        self.entry(id)?;
        if self.shuffle {
            self.new_round(Some(id));
        }
        self.order_cursor = self.playback_order.iter().position(|e| e == id);
        Ok(Candidate {
            id: id.to_owned(),
            history_index: None,
            replay: false,
        })
    }
    pub fn next_candidate(&mut self, natural: bool) -> Option<Candidate> {
        if natural && self.repeat == RepeatMode::One {
            if let Some(id) = self.current_entry.clone() {
                return Some(Candidate {
                    id,
                    history_index: self.history_cursor,
                    replay: true,
                });
            }
        }
        if let Some(c) = self.history_cursor {
            if let Some(id) = self.history.get(c + 1).cloned() {
                return Some(Candidate {
                    id,
                    history_index: Some(c + 1),
                    replay: false,
                });
            }
        }
        let mut index = self.order_cursor.map_or(0, |c| c + 1);
        if index >= self.playback_order.len() {
            if self.entries.is_empty() || self.repeat != RepeatMode::All {
                return None;
            }
            let last = self.current_entry.clone();
            self.new_round(None);
            if self.shuffle
                && self.playback_order.len() > 1
                && self.playback_order.first() == last.as_ref()
            {
                self.playback_order.swap(0, 1);
            }
            index = 0;
        }
        let id = self.playback_order.get(index)?.clone();
        self.order_cursor = Some(index);
        Some(Candidate {
            id,
            history_index: None,
            replay: false,
        })
    }
    pub fn previous_candidate(&self) -> Option<Candidate> {
        let index = self.history_cursor?.checked_sub(1)?;
        Some(Candidate {
            id: self.history[index].clone(),
            history_index: Some(index),
            replay: false,
        })
    }
    pub fn started(&mut self, candidate: Candidate) {
        self.current_entry = Some(candidate.id.clone());
        if let Some(index) = candidate.history_index {
            self.history_cursor = Some(index);
        } else if !candidate.replay {
            if let Some(c) = self.history_cursor {
                self.history.truncate(c + 1);
            }
            self.history.push(candidate.id);
            self.history_cursor = Some(self.history.len() - 1);
        }
        self.changed();
    }
    /// Failed loads are never added as visits. Move past failed forward-history candidates.
    pub fn rejected(&mut self, candidate: &Candidate) {
        if let Some(index) = candidate.history_index {
            self.history_cursor = Some(index);
        }
    }
    pub fn set_repeat(&mut self, mode: RepeatMode) {
        if self.repeat != mode {
            self.repeat = mode;
            self.changed();
        }
    }
    pub fn set_shuffle(&mut self, enabled: bool) {
        if self.shuffle == enabled {
            return;
        }
        let frontier = self
            .order_cursor
            .and_then(|i| self.playback_order.get(i))
            .cloned();
        self.shuffle = enabled;
        if enabled {
            // Keep the round's visited prefix. Shuffle only the remaining bag.
            let start = self.order_cursor.map_or(0, |c| c + 1);
            self.rng.shuffle(&mut self.playback_order[start..]);
        } else {
            self.playback_order = self.entries.iter().map(|e| e.id.clone()).collect();
            self.order_cursor =
                frontier.and_then(|id| self.playback_order.iter().position(|e| *e == id));
        }
        self.changed();
    }
    fn new_round(&mut self, first: Option<&str>) {
        self.playback_order = self.entries.iter().map(|e| e.id.clone()).collect();
        if self.shuffle {
            self.rng.shuffle(&mut self.playback_order);
        }
        if let Some(id) = first {
            if let Some(i) = self.playback_order.iter().position(|e| e == id) {
                self.playback_order.swap(0, i);
            }
        }
        self.order_cursor = None;
    }
    pub fn snapshot(&self, player: crate::models::playback::PlaybackStatus) -> QueueStatus {
        QueueStatus {
            entries: self.entries.clone(),
            playback_order: self.playback_order.clone(),
            current_entry: self.current_entry.clone(),
            history: self.history.clone(),
            history_cursor: self.history_cursor,
            shuffle: self.shuffle,
            repeat: self.repeat,
            revision: self.revision,
            player,
            warnings: vec![],
            last_error: None,
            automatic_revision: 0,
        }
    }
}

// SplitMix64 + rejection sampling + Fisher-Yates: deterministic, no runtime dependency.
#[derive(Clone)]
struct SeededRng(u64);
impl SeededRng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }
    fn shuffle<T>(&mut self, values: &mut [T]) {
        for i in (1..values.len()).rev() {
            let bound = (i + 1) as u64;
            let threshold = bound.wrapping_neg() % bound;
            let value = loop {
                let n = self.next();
                if n >= threshold {
                    break n;
                }
            };
            values.swap(i, (value % bound) as usize);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn queue(n: usize) -> PlaybackQueue {
        let mut q = PlaybackQueue::with_seed(42);
        q.append((0..n).map(|i| format!("/audio/{i}.wav")).collect());
        q
    }
    fn advance(q: &mut PlaybackQueue, natural: bool) -> Option<String> {
        let c = q.next_candidate(natural)?;
        let id = c.id.clone();
        q.started(c);
        Some(id)
    }
    #[test]
    fn independent_ids_duplicate_paths_replace_and_revision() {
        let mut q = queue(0);
        q.append(vec!["/same.mp3".into(); 2]);
        assert_ne!(q.entries[0].id, q.entries[1].id);
        let ids = q.entries.iter().map(|e| e.id.clone()).collect::<Vec<_>>();
        let revision = q.revision;
        q.move_entry(&ids[1], 0).unwrap();
        assert_eq!(q.entries[1].id, ids[0]);
        assert!(q.revision > revision);
        q.replace(vec!["/same.mp3".into()]);
        assert!(!ids.contains(&q.entries[0].id));
    }
    #[test]
    fn crud_priority_removal_and_clear() {
        let mut q = queue(4);
        let ids = q.playback_order.clone();
        assert_eq!(advance(&mut q, false), Some(ids[0].clone()));
        q.play_next(&ids[3]).unwrap();
        assert_eq!(q.entries[3].id, ids[3]);
        assert_eq!(advance(&mut q, false), Some(ids[3].clone()));
        assert!(!q.remove(&ids[1]).unwrap());
        assert!(q.remove(&ids[3]).unwrap());
        assert_eq!(q.current_entry, None);
        assert!(!q.history.contains(&ids[3]));
        assert!(q.remove("missing").is_err());
        assert!(q.move_entry(&ids[0], 100).is_err());
        q.clear();
        assert!(q.entries.is_empty() && q.history.is_empty() && q.playback_order.is_empty());
    }
    #[test]
    fn reorder_keeps_current_identity_and_changes_successor() {
        let mut q = queue(4);
        let ids = q.playback_order.clone();
        advance(&mut q, false);
        q.move_entry(&ids[3], 1).unwrap();
        assert_eq!(q.current_entry, Some(ids[0].clone()));
        assert_eq!(advance(&mut q, false), Some(ids[3].clone()));
    }
    #[test]
    fn real_history_back_and_forward_then_continue_frontier() {
        let mut q = queue(4);
        let ids = q.playback_order.clone();
        for _ in 0..3 {
            advance(&mut q, false);
        }
        let c = q.previous_candidate().unwrap();
        q.started(c);
        let c = q.previous_candidate().unwrap();
        q.started(c);
        assert_eq!(q.current_entry, Some(ids[0].clone()));
        assert_eq!(advance(&mut q, false), Some(ids[1].clone()));
        assert_eq!(advance(&mut q, false), Some(ids[2].clone()));
        assert_eq!(advance(&mut q, false), Some(ids[3].clone()));
        assert_eq!(q.history, ids);
    }
    #[test]
    fn shuffle_seed_round_is_unique_display_stable_and_history_survives_toggle() {
        let mut q = queue(20);
        let display = q.entries.clone();
        let original = q.playback_order.clone();
        let mut other = q.clone();
        q.set_shuffle(true);
        other.set_shuffle(true);
        assert_eq!(q.playback_order, other.playback_order);
        assert_ne!(q.playback_order, original);
        let mut played = vec![];
        for _ in 0..20 {
            played.push(advance(&mut q, false).unwrap());
        }
        let mut unique = played.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), 20);
        assert_eq!(q.entries, display);
        assert!(advance(&mut q, false).is_none());
        let c = q.previous_candidate().unwrap();
        q.started(c);
        let current = q.current_entry.clone();
        let history = q.history.clone();
        q.set_shuffle(false);
        assert_eq!(q.current_entry, current);
        assert_eq!(q.history, history);
        assert_eq!(advance(&mut q, false), played.last().cloned());
    }
    #[test]
    fn repeat_cross_product_manual_natural_empty_single_and_tail() {
        for n in [0, 1, 3] {
            for shuffle in [false, true] {
                for mode in [RepeatMode::Off, RepeatMode::One, RepeatMode::All] {
                    let mut q = queue(n);
                    q.set_shuffle(shuffle);
                    q.set_repeat(mode);
                    if n == 0 {
                        assert!(advance(&mut q, true).is_none());
                        continue;
                    }
                    advance(&mut q, false);
                    let current = q.current_entry.clone();
                    let mut natural = q.clone();
                    let result = advance(&mut natural, true);
                    if mode == RepeatMode::One {
                        assert_eq!(result, current);
                    }
                    for _ in 1..n {
                        advance(&mut q, false).unwrap();
                    }
                    let last = q.current_entry.clone();
                    let next = advance(&mut q, false);
                    if mode == RepeatMode::All {
                        assert!(next.is_some());
                        if shuffle && n > 1 {
                            assert_ne!(next, last);
                        }
                    } else {
                        assert!(next.is_none());
                    }
                }
            }
        }
    }
    #[test]
    fn many_shuffle_rounds_no_repeat_within_or_at_boundary() {
        let mut q = queue(8);
        q.set_shuffle(true);
        q.set_repeat(RepeatMode::All);
        let mut last = None;
        for _ in 0..100 {
            let mut round = vec![];
            for i in 0..8 {
                let id = advance(&mut q, false).unwrap();
                if i == 0 {
                    assert_ne!(last, Some(id.clone()));
                }
                last = Some(id.clone());
                round.push(id);
            }
            round.sort();
            round.dedup();
            assert_eq!(round.len(), 8);
        }
    }
    #[test]
    fn failed_candidate_never_becomes_history_and_append_is_noninterrupting() {
        let mut q = queue(3);
        advance(&mut q, false);
        let current = q.current_entry.clone();
        let failed = q.next_candidate(false).unwrap();
        q.rejected(&failed);
        let next = q.next_candidate(false).unwrap();
        q.started(next);
        assert!(!q.history.contains(&failed.id));
        q.append(vec!["/extra.wav".into()]);
        assert_eq!(q.history.len(), 2);
        assert_ne!(q.current_entry, current);
    }
}
