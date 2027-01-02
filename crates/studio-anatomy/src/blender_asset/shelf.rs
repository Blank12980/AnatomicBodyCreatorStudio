//! What was made for the last few figures and serves again while only their
//! pose changes. Threads share it.
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// The last `N` things, the latest at the end. Four are enough for a scene
/// that shows more than one figure. A copy of an asset starts with none.
pub(super) struct Shelf<K, V, const N: usize = 4>(Mutex<Vec<(K, Arc<V>)>>);

impl<K: PartialEq, V, const N: usize> Shelf<K, V, N> {
    /// A thread that panicked cannot leave a half-written entry behind.
    fn open(&self) -> MutexGuard<'_, Vec<(K, Arc<V>)>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn take(kept: &mut [(K, Arc<V>)], key: &K) -> Option<Arc<V>> {
        let i = kept.iter().position(|(k, _)| k == key)?;
        // What was asked for last stays the longest.
        kept[i..].rotate_left(1);
        kept.last().map(|(_, made)| made.clone())
    }

    pub fn find(&self, key: &K) -> Option<Arc<V>> {
        Self::take(&mut self.open(), key)
    }

    /// The latest thing that has an answer.
    pub fn ask<T>(&self, answer: impl FnMut(&V) -> Option<T>) -> Option<T> {
        let kept = self.open();
        kept.iter().rev().map(|(_, v)| &**v).find_map(answer)
    }

    /// Puts a thing on the shelf. When two threads made the same one, both go
    /// on with the first.
    pub fn keep(&self, key: K, made: V) -> Arc<V> {
        let mut kept = self.open();
        if let Some(first) = Self::take(&mut kept, &key) {
            return first;
        }
        if kept.len() == N {
            kept.remove(0);
        }
        let made = Arc::new(made);
        kept.push((key, made.clone()));
        made
    }
}

impl<K, V, const N: usize> Default for Shelf<K, V, N> {
    fn default() -> Self {
        Self(Mutex::new(Vec::with_capacity(N)))
    }
}

impl<K, V, const N: usize> Clone for Shelf<K, V, N> {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl<K, V, const N: usize> std::fmt::Debug for Shelf<K, V, N> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Shelf of {N}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_things_asked_for_stay_and_threads_share_the_first_one() {
        let shelf = Shelf::<u8, String, 2>::default();
        let one = shelf.keep(1, "one".into());
        shelf.keep(2, "two".into());
        assert!(Arc::ptr_eq(&one, &shelf.find(&1).unwrap()));
        // Two is the older one now, whatever was made first.
        shelf.keep(3, "three".into());
        assert!(shelf.find(&2).is_none() && shelf.find(&1).is_some());

        assert!(Arc::ptr_eq(&one, &shelf.keep(1, "again".into())));
        assert_eq!(shelf.ask(|v| v.find('n')), Some(1));
        assert_eq!(shelf.ask(|v| v.strip_prefix("th").map(str::len)), Some(3));
        assert!(shelf.clone().find(&1).is_none());
    }
}
