use std::{collections::HashMap, sync::RwLock};

/// The sequence number of the last invalidation of each kind.
#[derive(Clone, Copy, Default)]
pub(crate) struct Marks {
    /// The old page may still be served while a new one renders.
    pub stale: u64,
    /// The old page must not be served again.
    pub expired: u64,
}

impl Marks {
    fn merge(&mut self, other: Marks) {
        self.stale = self.stale.max(other.stale);
        self.expired = self.expired.max(other.expired);
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Kind {
    Stale,
    Expired,
}

/// Remembers when each tag was last invalidated.
///
/// Pages compare these marks with the moment their render *started*. That makes
/// invalidation O(1) however many pages carry the tag, and it catches a tag that
/// is invalidated while a page is still rendering from the old data.
pub(crate) struct Tags {
    inner: RwLock<Inner>,
    max: usize,
}

#[derive(Default)]
struct Inner {
    seq: u64,
    marks: HashMap<String, Marks>,
    /// Applies to every tag. Raised when `marks` is full and has to be dropped,
    /// so forgetting a mark can only refresh too much, never too little.
    floor: Marks,
}

impl Tags {
    /// Counts on from `seq`, which an earlier run of the program reached.
    pub fn new(max: usize, seq: u64) -> Self {
        Self { inner: RwLock::new(Inner { seq, ..Default::default() }), max }
    }

    pub fn now(&self) -> u64 {
        self.inner.read().unwrap().seq
    }

    pub fn invalidate(&self, tag: &str, kind: Kind) -> u64 {
        let mut inner = self.inner.write().unwrap();
        inner.seq += 1;
        let seq = inner.seq;
        if inner.marks.len() >= self.max && !inner.marks.contains_key(tag) {
            let dropped = std::mem::take(&mut inner.marks);
            for marks in dropped.into_values() {
                inner.floor.merge(marks);
            }
        }
        let marks = inner.marks.entry(tag.to_owned()).or_default();
        match kind {
            Kind::Stale => marks.stale = seq,
            Kind::Expired => marks.expired = seq,
        }
        seq
    }

    pub fn latest<'a>(&self, tags: impl Iterator<Item = &'a str>) -> Marks {
        let inner = self.inner.read().unwrap();
        let mut latest = inner.floor;
        for tag in tags {
            if let Some(marks) = inner.marks.get(tag) {
                latest.merge(*marks);
            }
        }
        latest
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forgetting_marks_never_hides_an_invalidation() {
        let tags = Tags::new(2, 0);
        let start = tags.now();
        for tag in ["a", "b", "c", "d"] {
            tags.invalidate(tag, Kind::Stale);
        }
        assert!(tags.inner.read().unwrap().marks.len() <= 2);
        for tag in ["a", "b", "c", "d"] {
            assert!(tags.latest([tag].into_iter()).stale > start, "{tag}");
        }
    }
}
