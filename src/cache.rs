use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

/// Bounded insertion-ordered cache. Rejected duplicates do not extend expiry.
pub struct TimedSet {
    ttl: Duration,
    capacity: usize,
    entries: VecDeque<(String, Instant)>,
}

impl TimedSet {
    pub fn new(ttl: Duration, capacity: usize) -> Self {
        Self {
            ttl,
            capacity: capacity.max(1),
            entries: VecDeque::new(),
        }
    }
    fn prune(&mut self, now: Instant) {
        while self
            .entries
            .front()
            .is_some_and(|(_, time)| now.duration_since(*time) >= self.ttl)
        {
            self.entries.pop_front();
        }
    }
    pub fn contains(&mut self, key: &str) -> bool {
        self.contains_at(key, Instant::now())
    }
    fn contains_at(&mut self, key: &str, now: Instant) -> bool {
        self.prune(now);
        self.entries.iter().any(|(k, _)| k == key)
    }
    pub fn insert(&mut self, key: String) -> bool {
        self.insert_at(key, Instant::now())
    }
    fn insert_at(&mut self, key: String, now: Instant) -> bool {
        if self.contains_at(&key, now) {
            return false;
        }
        self.entries.push_back((key, now));
        while self.entries.len() > self.capacity {
            self.entries.pop_front();
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn expiry_is_exact_and_duplicates_do_not_refresh() {
        let now = Instant::now();
        let mut cache = TimedSet::new(Duration::from_secs(5), 2);
        assert!(cache.insert_at("a".into(), now));
        assert!(!cache.insert_at("a".into(), now + Duration::from_secs(4)));
        assert!(cache.insert_at("b".into(), now));
        assert!(cache.insert_at("a".into(), now + Duration::from_secs(5)));
    }
    #[test]
    fn oldest_eviction_and_zero_ttl() {
        let mut cache = TimedSet::new(Duration::from_secs(60), 2);
        for key in ["a", "b", "c"] {
            assert!(cache.insert(key.into()));
        }
        assert!(!cache.contains("a"));
        assert!(cache.contains("b"));
        let mut cache = TimedSet::new(Duration::ZERO, 0);
        assert!(cache.insert("a".into()));
        assert!(cache.insert("a".into()));
    }
}
