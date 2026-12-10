//! Tables that hold exactly one entry per variant of a key enum.
//!
//! Plant records (components, feeders, fire zones, flood areas) are stored as a
//! `Vec` in the order of the key's `ALL` list. [`complete`] restores that
//! invariant after deserialisation, so a save with missing, extra or reordered
//! entries still loads, and [`slot`] then finds a key's entry without searching.

/// Reorder `v` to follow `all`, keeping one entry per key and creating missing ones.
pub(crate) fn complete<T, K: Copy + PartialEq>(mut v: Vec<T>, all: &[K], key: impl Fn(&T) -> K, make: impl Fn(K) -> T) -> Vec<T> {
    let mut out = Vec::with_capacity(all.len());
    for &k in all {
        match v.iter().position(|t| key(t) == k) {
            Some(i) => out.push(v.swap_remove(i)),
            None => out.push(make(k)),
        }
    }
    out
}

/// Index of `k` in `all` (the table slot that [`complete`] gave it).
pub(crate) fn slot<K: Copy + PartialEq>(all: &[K], k: K) -> usize {
    all.iter().position(|&x| x == k).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn complete_reorders_fills_and_drops() {
        let all = [1, 2, 3];
        let v = vec![(3, 'c'), (9, 'z'), (1, 'a'), (1, 'b')];
        let out = complete(v, &all, |t| t.0, |k| (k, '-'));
        assert_eq!(out, vec![(1, 'a'), (2, '-'), (3, 'c')]);
        assert_eq!(slot(&all, 3), 2);
    }
}
