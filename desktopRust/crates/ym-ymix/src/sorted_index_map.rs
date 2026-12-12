use std::borrow::Borrow;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::hash::Hash;

/// Values kept in `compare` order, each under its own key, with the index of a key at hand. A
/// [`Self::put`] moves a value from where it was toward its new place one step at a time, so a change
/// of a few places costs a few moves, not a sort. `compare` must be a total order over the held values
/// (no two compare equal), and a value must not change its order while held other than through `put`
/// or [`Self::update`].
pub struct SortedIndexMap<K, V> {
    compare: fn(&V, &V) -> Ordering,
    items: Vec<V>,
    keys: Vec<K>,
    indices: HashMap<K, usize>,
}

impl<K: Clone + Eq + Hash, V> SortedIndexMap<K, V> {
    pub fn new(compare: fn(&V, &V) -> Ordering) -> Self {
        Self { compare, items: Vec::new(), keys: Vec::new(), indices: HashMap::new() }
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// In order.
    pub fn values(&self) -> &[V] {
        &self.items
    }

    pub fn index_of<Q: Hash + Eq + ?Sized>(&self, key: &Q) -> Option<usize>
    where
        K: Borrow<Q>,
    {
        self.indices.get(key).copied()
    }

    pub fn get<Q: Hash + Eq + ?Sized>(&self, key: &Q) -> Option<&V>
    where
        K: Borrow<Q>,
    {
        self.indices.get(key).map(|&index| &self.items[index])
    }

    pub fn contains<Q: Hash + Eq + ?Sized>(&self, key: &Q) -> bool
    where
        K: Borrow<Q>,
    {
        self.indices.contains_key(key)
    }

    /// Puts `value` under `key` in its place; the value it replaced, if any.
    pub fn put(&mut self, key: K, value: V) -> Option<V> {
        let (index, order) = match self.indices.get(&key) {
            Some(&held) => (held, (self.compare)(&value, &self.items[held])),
            None => {
                let index = self.items.len();
                self.items.push(value);
                self.indices.insert(key.clone(), index);
                self.keys.push(key);
                self.settle(index, Ordering::Less);
                return None;
            }
        };
        let old = std::mem::replace(&mut self.items[index], value);
        self.settle(index, order);
        Some(old)
    }

    /// Changes the value under `key` in place, then moves it to its new place; false when `key` isn't held.
    pub fn update<Q: Hash + Eq + ?Sized>(&mut self, key: &Q, change: impl FnOnce(&mut V)) -> bool
    where
        K: Borrow<Q>,
    {
        let Some(&index) = self.indices.get(key) else { return false };
        change(&mut self.items[index]);
        let up = index > 0 && (self.compare)(&self.items[index], &self.items[index - 1]) == Ordering::Less;
        self.settle(index, if up { Ordering::Less } else { Ordering::Greater });
        true
    }

    pub fn remove<Q: Hash + Eq + ?Sized>(&mut self, key: &Q) -> Option<V>
    where
        K: Borrow<Q>,
    {
        let index = self.indices.remove(key)?;
        self.keys.remove(index);
        let old = self.items.remove(index);
        for (moved, moved_key) in self.keys.iter().enumerate().skip(index) {
            if let Some(held) = self.indices.get_mut::<K>(moved_key) {
                *held = moved;
            }
        }
        Some(old)
    }

    /// Drops every value past the first `size`.
    pub fn trim(&mut self, size: usize) {
        while self.items.len() > size {
            if let Some(key) = self.keys.pop() {
                self.indices.remove(&key);
            }
            self.items.pop();
        }
    }

    pub fn clear(&mut self) {
        self.items.clear();
        self.keys.clear();
        self.indices.clear();
    }

    /// Swaps the entry at `index` step by step toward where `order` (its order against what it was)
    /// says it belongs; its final index, every moved key's index updated.
    fn settle(&mut self, mut index: usize, order: Ordering) -> usize {
        match order {
            Ordering::Greater => {
                while index + 1 < self.items.len()
                    && (self.compare)(&self.items[index], &self.items[index + 1]) == Ordering::Greater
                {
                    self.swap(index, index + 1);
                    index += 1;
                }
            }
            Ordering::Less => {
                while index > 0 && (self.compare)(&self.items[index], &self.items[index - 1]) == Ordering::Less {
                    self.swap(index, index - 1);
                    index -= 1;
                }
            }
            Ordering::Equal => {}
        }
        self.set_index(index);
        index
    }

    fn swap(&mut self, from: usize, to: usize) {
        self.items.swap(from, to);
        self.keys.swap(from, to);
        self.set_index(from);
    }

    fn set_index(&mut self, index: usize) {
        if let Some(held) = self.indices.get_mut(&self.keys[index]) {
            *held = index;
        }
    }
}
