use std::collections::VecDeque;

/// A folder-local, bounded LRU. Empty images also remember failed decodes.
pub struct ThumbnailCache<T> {
    entries: VecDeque<(usize, T)>,
    capacity: usize,
}

impl<T: Clone> ThumbnailCache<T> {
    pub fn new(capacity: usize) -> Self {
        assert!(capacity > 0);
        Self {
            entries: VecDeque::new(),
            capacity,
        }
    }

    pub fn get(&mut self, index: usize) -> Option<T> {
        let position = self.entries.iter().position(|(key, _)| *key == index)?;
        let entry = self.entries.remove(position).unwrap();
        let value = entry.1.clone();
        self.entries.push_back(entry);
        Some(value)
    }

    pub fn insert(&mut self, index: usize, value: T) {
        if let Some(position) = self.entries.iter().position(|(key, _)| *key == index) {
            self.entries.remove(position);
        }
        self.entries.push_back((index, value));
        while self.entries.len() > self.capacity {
            self.entries.pop_front();
        }
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// Follows an album whose order changed. Entries without a new place are dropped.
    pub fn remap(&mut self, place: impl Fn(usize) -> Option<usize>) {
        let entries = std::mem::take(&mut self.entries);
        self.entries = entries
            .into_iter()
            .filter_map(|(index, value)| Some((place(index)?, value)))
            .collect();
    }

    /// Follows an album that lost the photo at `index`, moving later photos up.
    pub fn remove(&mut self, index: usize) {
        self.entries.retain(|(key, _)| *key != index);
        for (key, _) in &mut self.entries {
            if *key > index {
                *key -= 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reuse_keeps_recent_thumbnails_and_evicts_oldest() {
        let mut cache = ThumbnailCache::new(2);
        cache.insert(0, "first");
        cache.insert(1, "second");
        assert_eq!(cache.get(0), Some("first"));
        cache.insert(2, "third");
        assert_eq!(cache.get(1), None);
        assert_eq!(cache.get(0), Some("first"));
        assert_eq!(cache.get(2), Some("third"));
    }

    #[test]
    fn removal_drops_one_entry_and_moves_later_ones_up() {
        let mut cache = ThumbnailCache::new(4);
        cache.insert(0, "first");
        cache.insert(1, "second");
        cache.insert(2, "third");
        cache.remove(1);
        assert_eq!(cache.get(0), Some("first"));
        assert_eq!(cache.get(1), Some("third"));
        assert_eq!(cache.get(2), None);
    }

    #[test]
    fn remapping_moves_entries_and_drops_those_without_a_place() {
        let mut cache = ThumbnailCache::new(4);
        cache.insert(0, "first");
        cache.insert(1, "second");
        cache.remap(|index| (index == 1).then_some(5));
        assert_eq!(cache.get(5), Some("second"));
        assert_eq!(cache.get(0), None);
        assert_eq!(cache.get(1), None);
    }

    #[test]
    fn failures_are_remembered_until_folder_reset() {
        let mut cache = ThumbnailCache::<Option<u8>>::new(2);
        cache.insert(0, None);
        assert_eq!(cache.get(0), Some(None));
        cache.clear();
        assert_eq!(cache.get(0), None);
    }
}
