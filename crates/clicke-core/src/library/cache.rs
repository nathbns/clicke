//! A memory cache bounded by the bytes it holds (the thumbnails' `NSCache` with a total cost
//! limit): the least recently used entries go first.

use std::collections::HashMap;
use std::hash::Hash;

#[derive(Clone, Debug)]
pub struct CostCache<K, V> {
    limit: usize,
    total: usize,
    tick: u64,
    entries: HashMap<K, (V, usize, u64)>,
}

impl<K: Eq + Hash + Clone, V: Clone> CostCache<K, V> {
    /// A cache holding at most `limit` (the sum of the entries' costs).
    pub fn new(limit: usize) -> CostCache<K, V> { CostCache { limit, total: 0, tick: 0, entries: HashMap::new() } }

    pub fn get(&mut self, key: &K) -> Option<V> {
        self.tick += 1;
        let tick = self.tick;
        self.entries.get_mut(key).map(|(value, _, used)| {
            *used = tick;
            value.clone()
        })
    }

    /// The value without marking it used (a view reading the cache).
    pub fn peek(&self, key: &K) -> Option<&V> { self.entries.get(key).map(|(value, _, _)| value) }

    pub fn contains(&self, key: &K) -> bool { self.entries.contains_key(key) }

    /// Keeps `value`, evicting the least recently used entries past the limit. An entry larger
    /// than the whole limit isn't kept.
    pub fn insert(&mut self, key: K, value: V, cost: usize) {
        self.remove(&key);
        if cost > self.limit {
            return;
        }
        while self.total + cost > self.limit {
            let Some(oldest) = self.entries.iter().min_by_key(|(_, (_, _, used))| *used).map(|(k, _)| k.clone()) else { break };
            self.remove(&oldest);
        }
        self.tick += 1;
        self.total += cost;
        self.entries.insert(key, (value, cost, self.tick));
    }

    pub fn remove(&mut self, key: &K) {
        if let Some((_, cost, _)) = self.entries.remove(key) {
            self.total -= cost;
        }
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.total = 0;
    }

    /// The sum of the entries' costs.
    pub fn total_cost(&self) -> usize { self.total }

    pub fn len(&self) -> usize { self.entries.len() }

    pub fn is_empty(&self) -> bool { self.entries.is_empty() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evicts_the_least_recently_used() {
        let mut cache = CostCache::new(10);
        cache.insert("a", 1, 4);
        cache.insert("b", 2, 4);
        assert_eq!(cache.get(&"a"), Some(1));
        cache.insert("c", 3, 4);
        assert!(cache.contains(&"a"));
        assert!(!cache.contains(&"b"));
        assert_eq!(cache.total_cost(), 8);
        cache.insert("huge", 9, 11);
        assert!(!cache.contains(&"huge"));
        cache.remove(&"a");
        assert_eq!(cache.total_cost(), 4);
        cache.clear();
        assert!(cache.is_empty());
    }
}
