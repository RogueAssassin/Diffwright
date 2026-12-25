//! Brings the comparison up to date after an edit by looking only around what changed, so that typing
//! stays quick in large files. Loading, reloading and changing the options still compare everything.

use super::TextTab;
use crate::diff::{self, Row, RowKind};
use crate::syntax;
use std::ops::Range;

/// Rows compared again either side of the edit.
const MARGIN: usize = 100;

/// The lines that differ between two versions of a file, as ranges in the old one and the new one.
fn changed(old: &[String], new: &[&str]) -> Option<(Range<usize>, Range<usize>)> {
    let p = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    if p == old.len() && p == new.len() {
        return None;
    }
    let most = old.len().min(new.len()) - p;
    let s = old.iter().rev().zip(new.iter().rev()).take(most).take_while(|(a, b)| a == b).count();
    Some((p..old.len() - s, p..new.len() - s))
}

/// Matching lines on both sides: a safe place to start or stop comparing.
fn anchor(r: &Row) -> bool {
    r.kind == RowKind::Same && r.left.is_some() && r.right.is_some()
}

impl TextTab {
    pub(super) fn recompute_edit(&mut self) {
        let l = diff::split_lines(&self.left);
        let r = diff::split_lines(&self.right);
        let edits = [changed(&self.ll, &l), changed(&self.rl, &r)];
        if edits.iter().any(Option::is_some) {
            let index = |row: &Row, side: usize| if side == 0 { row.left } else { row.right };
            // the first and last rows that hold a changed line, or a line past where one was put in
            let touches = |row: &Row, f: &dyn Fn(usize, &Range<usize>) -> bool| {
                (0..2).any(|k| matches!((index(row, k), &edits[k]), (Some(i), Some(e)) if f(i, &e.0)))
            };
            let first = self.rows.iter().position(|row| touches(row, &|i, e| i >= e.start)).unwrap_or(self.rows.len());
            let after = self.rows.iter().rposition(|row| touches(row, &|i, e| i < e.end)).map_or(0, |i| i + 1);
            let mut a = first.min(after).saturating_sub(MARGIN);
            while a > 0 && !anchor(&self.rows[a - 1]) {
                a -= 1;
            }
            let mut b = (first.max(after) + MARGIN).min(self.rows.len());
            while b < self.rows.len() && !anchor(&self.rows[b]) {
                b += 1;
            }

            let lens = [(self.ll.len(), l.len()), (self.rl.len(), r.len())];
            // the lines of each side that rows a..b cover, in the new text
            let window: [Range<usize>; 2] = std::array::from_fn(|k| {
                let start = if a == 0 { 0 } else { index(&self.rows[a - 1], k).map_or(0, |i| i + 1) };
                let old_end = if b == self.rows.len() { lens[k].0 } else { index(&self.rows[b], k).unwrap_or(lens[k].0) };
                start..old_end + lens[k].1 - lens[k].0
            });
            let mut rows = diff::align_lines(&l[window[0].clone()], &r[window[1].clone()], &self.opts, self.patience);
            for row in &mut rows {
                row.left = row.left.map(|i| i + window[0].start);
                row.right = row.right.map(|i| i + window[1].start);
            }
            for row in &mut self.rows[b..] {
                row.left = row.left.map(|i| i + lens[0].1 - lens[0].0);
                row.right = row.right.map(|i| i + lens[1].1 - lens[1].0);
            }
            self.rows.splice(a..b, rows);

            let widest = self.tab[0].max(self.tab[1]) - 1;
            for (k, (edit, new)) in edits.iter().zip([&l, &r]).enumerate() {
                let Some((was, now)) = edit else { continue };
                let lines = if k == 0 { &mut self.ll } else { &mut self.rl };
                lines.splice(was.clone(), new[now.clone()].iter().map(|s| s.to_string()));
                syntax::update_states(self.lang[k], lines, &mut self.block[k], was, now);
                let longest = new[now.clone()].iter().map(|s| s.chars().count() + s.matches('\t').count() * widest).max().unwrap_or(0);
                self.max_chars = self.max_chars.max(longest);
            }
        }
        self.finish_compare();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diff::DiffOptions;

    fn check(t: &mut TextTab, what: &str) {
        t.recompute_edit();
        let (rows, block, ll, rl) = (t.rows.clone(), t.block.clone(), t.ll.clone(), t.rl.clone());
        t.recompute();
        assert_eq!((ll, rl, block), (t.ll.clone(), t.rl.clone(), t.block.clone()), "{what}");
        assert_eq!(rows.len(), t.rows.len(), "{what}");
        for (x, y) in rows.iter().zip(&t.rows) {
            assert!(x.left == y.left && x.right == y.right && x.kind == y.kind, "{what}: {x:?} {y:?}");
        }
    }

    #[test]
    fn gives_the_same_result_as_comparing_everything() {
        let text = |mark: usize| (0..1000).map(|i| if i % 90 == mark { format!("other {i}\n") } else { format!("let v{i} = {i};\n") }).collect::<String>();
        let mut t = TextTab::from_text(&text(3), &text(40), DiffOptions::default());
        let edits: [(&str, usize, usize, &str); 9] = [
            ("type on a line", 500, 1, "let changed = 1;\n"),
            ("put it back", 500, 1, "let v500 = 500;\n"),
            ("new line", 600, 0, "brand new\n"),
            ("remove lines", 700, 3, ""),
            ("first line", 0, 1, "start\n"),
            ("last line", 990, 1, "end\n"),
            ("add at the end", usize::MAX, 0, "after the end\n"),
            ("open a comment", 100, 0, "/*\n"),
            ("close it", 140, 0, "*/\n"),
        ];
        for (what, at, remove, insert) in edits {
            for right in [false, true] {
                let side = if right { &mut t.right } else { &mut t.left };
                let mut lines: Vec<&str> = side.split_inclusive('\n').collect();
                let at = at.min(lines.len());
                lines.splice(at..(at + remove).min(lines.len()), (!insert.is_empty()).then_some(insert));
                *side = lines.concat();
                check(&mut t, what);
            }
        }
        for empty in [true, false] {
            t.left = if empty { String::new() } else { "one\n".into() };
            check(&mut t, "emptied and refilled");
        }
    }
}
