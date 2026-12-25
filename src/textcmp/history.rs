//! Undo steps. Only the newest is held in full; each older one is what differs from the one after it,
//! so a long run of edits to a large file does not keep a hundred copies of it.

#[derive(Clone, PartialEq, Debug)]
pub struct Snapshot {
    pub left: String,
    pub right: String,
    pub left_dirty: bool,
    pub right_dirty: bool,
}

/// How to get one text back from a newer one: keep its start and end, and put `middle` between them.
struct Patch {
    start: usize,
    end: usize,
    middle: String,
}

impl Patch {
    fn new(older: &str, newer: &str) -> Self {
        let (a, b) = (older.as_bytes(), newer.as_bytes());
        let mut start = a.iter().zip(b).take_while(|(x, y)| x == y).count();
        while !older.is_char_boundary(start) {
            start -= 1;
        }
        let most = a.len().min(b.len()) - start;
        let mut end = a.iter().rev().zip(b.iter().rev()).take(most).take_while(|(x, y)| x == y).count();
        while !older.is_char_boundary(a.len() - end) {
            end -= 1;
        }
        Self { start, end, middle: older[start..a.len() - end].to_string() }
    }

    fn apply(&self, newer: &str) -> String {
        [&newer[..self.start], &self.middle, &newer[newer.len() - self.end..]].concat()
    }
}

struct Step {
    left: Patch,
    right: Patch,
    left_dirty: bool,
    right_dirty: bool,
}

const LIMIT: usize = 100;

#[derive(Default)]
pub struct History {
    newest: Option<Snapshot>,
    older: std::collections::VecDeque<Step>,
}

impl History {
    pub fn is_empty(&self) -> bool {
        self.newest.is_none()
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn push(&mut self, s: Snapshot) {
        if let Some(was) = self.newest.take() {
            self.older.push_back(Step { left: Patch::new(&was.left, &s.left), right: Patch::new(&was.right, &s.right), left_dirty: was.left_dirty, right_dirty: was.right_dirty });
            if self.older.len() >= LIMIT {
                self.older.pop_front();
            }
        }
        self.newest = Some(s);
    }

    pub fn pop(&mut self) -> Option<Snapshot> {
        let top = self.newest.take()?;
        self.newest = self.older.pop_back().map(|s| Snapshot { left: s.left.apply(&top.left), right: s.right.apply(&top.right), left_dirty: s.left_dirty, right_dirty: s.right_dirty });
        Some(top)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap(left: &str) -> Snapshot {
        Snapshot { left: left.into(), right: "same\n".into(), left_dirty: !left.is_empty(), right_dirty: false }
    }

    #[test]
    fn gives_back_every_step_newest_first() {
        let texts = ["", "héllo\n", "hèllo\n", "hèllo\nhèllo\n", "x\n", "x\n", "", "ü"];
        let mut h = History::default();
        for t in texts {
            h.push(snap(t));
        }
        for t in texts.iter().rev() {
            assert_eq!(h.pop(), Some(snap(t)));
        }
        assert_eq!(h.pop(), None);
    }

    #[test]
    fn keeps_the_last_hundred_and_only_the_changes() {
        let big = "line\n".repeat(1000);
        let mut h = History::default();
        for i in 0..150 {
            h.push(snap(&format!("{big}{i}\n")));
        }
        assert!(h.older.iter().all(|s| s.left.middle.len() < 8));
        let mut n = 0;
        while let Some(s) = h.pop() {
            assert!(s.left.ends_with(&format!("{}\n", 149 - n)));
            n += 1;
        }
        assert_eq!(n, 100);
    }
}
