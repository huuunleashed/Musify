//! A small in-memory cache with a time-to-live per entry.

use std::{
    collections::HashMap,
    hash::Hash,
    sync::Mutex,
    time::{Duration, Instant},
};

struct Entry<V> {
    value: V,
    expires_at: Instant,
}

pub struct TtlCache<K, V> {
    ttl: Duration,
    capacity: usize,
    entries: Mutex<HashMap<K, Entry<V>>>,
}

impl<K: Eq + Hash + Clone, V: Clone> TtlCache<K, V> {
    pub fn new(ttl: Duration, capacity: usize) -> Self {
        Self {
            ttl,
            capacity,
            entries: Mutex::new(HashMap::new()),
        }
    }

    pub fn get(&self, key: &K) -> Option<V> {
        self.get_at(key, Instant::now())
    }

    pub fn insert(&self, key: K, value: V) {
        self.insert_at(key, value, Instant::now());
    }

    fn get_at(&self, key: &K, now: Instant) -> Option<V> {
        let mut entries = self.entries.lock().unwrap_or_else(|p| p.into_inner());
        match entries.get(key) {
            Some(entry) if entry.expires_at > now => Some(entry.value.clone()),
            Some(_) => {
                entries.remove(key);
                None
            }
            None => None,
        }
    }

    fn insert_at(&self, key: K, value: V, now: Instant) {
        let mut entries = self.entries.lock().unwrap_or_else(|p| p.into_inner());
        if entries.len() >= self.capacity && !entries.contains_key(&key) {
            entries.retain(|_, entry| entry.expires_at > now);
            // Still full of live entries: drop the one closest to expiring.
            if entries.len() >= self.capacity
                && let Some(oldest) = entries
                    .iter()
                    .min_by_key(|(_, entry)| entry.expires_at)
                    .map(|(key, _)| key.clone())
            {
                entries.remove(&oldest);
            }
        }
        entries.insert(
            key,
            Entry {
                value,
                expires_at: now + self.ttl,
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_expire_after_the_ttl() {
        let cache = TtlCache::new(Duration::from_secs(10), 8);
        let start = Instant::now();
        cache.insert_at("a", 1, start);
        assert_eq!(cache.get_at(&"a", start + Duration::from_secs(9)), Some(1));
        assert_eq!(cache.get_at(&"a", start + Duration::from_secs(10)), None);
    }

    #[test]
    fn a_full_cache_evicts_expired_entries_first_then_the_oldest() {
        let cache = TtlCache::new(Duration::from_secs(10), 2);
        let start = Instant::now();
        cache.insert_at("a", 1, start);
        cache.insert_at("b", 2, start + Duration::from_secs(5));

        // "a" has expired by now, so it makes room.
        let later = start + Duration::from_secs(11);
        cache.insert_at("c", 3, later);
        assert_eq!(cache.get_at(&"a", later), None);
        assert_eq!(cache.get_at(&"b", later), Some(2));

        // Both live: the one expiring soonest ("b") goes.
        cache.insert_at("d", 4, later);
        assert_eq!(cache.get_at(&"b", later), None);
        assert_eq!(cache.get_at(&"c", later), Some(3));
        assert_eq!(cache.get_at(&"d", later), Some(4));
    }

    #[test]
    fn overwriting_a_key_does_not_evict_others() {
        let cache = TtlCache::new(Duration::from_secs(10), 2);
        let now = Instant::now();
        cache.insert_at("a", 1, now);
        cache.insert_at("b", 2, now);
        cache.insert_at("a", 9, now);
        assert_eq!(cache.get_at(&"a", now), Some(9));
        assert_eq!(cache.get_at(&"b", now), Some(2));
    }
}
