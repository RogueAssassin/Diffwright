//! Comparison engine: line alignment, in-line character highlights and three-way merge.

use similar::{Algorithm, DiffOp, TextDiff, capture_diff_slices};
use std::ops::Range;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DiffOptions {
    pub ignore_case: bool,
    /// Ignore spaces/tabs at the start and end of each line.
    pub ignore_edge_ws: bool,
    /// Ignore all whitespace differences inside lines.
    pub ignore_all_ws: bool,
    /// Skip blank lines when deciding equality.
    pub ignore_blank_lines: bool,
    /// What the rules above let through is a minor difference, shown apart from the rest.
    /// With this on, minor differences are not shown at all: the lines count as the same.
    pub ignore_unimportant: bool,
}

impl Default for DiffOptions {
    fn default() -> Self {
        Self {
            ignore_case: false,
            ignore_edge_ws: true,
            ignore_all_ws: false,
            ignore_blank_lines: true,
            ignore_unimportant: false,
        }
    }
}

pub fn normalize(line: &str, o: &DiffOptions) -> String {
    let mut s: String = if o.ignore_all_ws {
        line.chars().filter(|c| !c.is_whitespace()).collect()
    } else if o.ignore_edge_ws {
        line.trim().to_string()
    } else {
        line.to_string()
    };
    if o.ignore_case {
        s = s.to_lowercase();
    }
    s
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RowKind {
    Same,
    /// Lines differ only in ways the ignore rules call unimportant.
    Unimportant,
    Changed,
    LeftOnly,
    RightOnly,
}

#[derive(Clone, Copy, Debug)]
pub struct Row {
    pub left: Option<usize>,
    pub right: Option<usize>,
    pub kind: RowKind,
}

/// Split into lines, dropping the line terminator (handles \n and \r\n).
pub fn split_lines(text: &str) -> Vec<&str> {
    if text.is_empty() {
        return Vec::new();
    }
    let mut v: Vec<&str> = text.split('\n').collect();
    if text.ends_with('\n') {
        v.pop();
    }
    v.into_iter()
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .collect()
}

/// Align two line lists into display rows.
pub fn align_lines(left: &[&str], right: &[&str], o: &DiffOptions, patience: bool) -> Vec<Row> {
    let nl: Vec<String> = left.iter().map(|l| normalize(l, o)).collect();
    let nr: Vec<String> = right.iter().map(|l| normalize(l, o)).collect();
    let algo = if patience { Algorithm::Patience } else { Algorithm::Myers };
    let ops = capture_diff_slices(algo, &nl, &nr);
    let mut rows = Vec::with_capacity(left.len().max(right.len()));
    for op in ops {
        match op {
            DiffOp::Equal { old_index, new_index, len } => {
                for k in 0..len {
                    let (a, b) = (old_index + k, new_index + k);
                    let kind = if left[a] == right[b] { RowKind::Same } else { RowKind::Unimportant };
                    rows.push(Row { left: Some(a), right: Some(b), kind });
                }
            }
            DiffOp::Delete { old_index, old_len, .. } => {
                for k in 0..old_len {
                    rows.push(Row { left: Some(old_index + k), right: None, kind: RowKind::LeftOnly });
                }
            }
            DiffOp::Insert { new_index, new_len, .. } => {
                for k in 0..new_len {
                    rows.push(Row { left: None, right: Some(new_index + k), kind: RowKind::RightOnly });
                }
            }
            DiffOp::Replace { old_index, old_len, new_index, new_len } => {
                for (a, b) in pair_block(&left[old_index..old_index + old_len], &right[new_index..new_index + new_len]) {
                    let kind = match (a, b) {
                        (Some(_), Some(_)) => RowKind::Changed,
                        (Some(_), None) => RowKind::LeftOnly,
                        _ => RowKind::RightOnly,
                    };
                    rows.push(Row { left: a.map(|a| old_index + a), right: b.map(|b| new_index + b), kind });
                }
            }
        }
    }
    if o.ignore_blank_lines {
        // a blank line that only one side has is a minor difference
        for r in rows.iter_mut() {
            let lb = r.left.map(|i| left[i].trim().is_empty());
            let rb = r.right.map(|i| right[i].trim().is_empty());
            let blank_only = match (lb, rb) {
                (Some(a), None) => a,
                (None, Some(b)) => b,
                _ => false,
            };
            if blank_only {
                r.kind = RowKind::Unimportant;
            }
        }
    }
    if o.ignore_unimportant {
        for r in rows.iter_mut().filter(|r| r.kind == RowKind::Unimportant) {
            r.kind = RowKind::Same;
        }
    }
    rows
}

/// Pairs up the lines of a replaced block so that the most alike sit side by side and the rest stand
/// alone, keeping both sides in order. Very large blocks are paired by position.
fn pair_block(left: &[&str], right: &[&str]) -> Vec<(Option<usize>, Option<usize>)> {
    let (n, m) = (left.len(), right.len());
    if n.saturating_mul(m) > 10_000 {
        return (0..n.max(m)).map(|k| ((k < n).then_some(k), (k < m).then_some(k))).collect();
    }
    let cut = |s: &str| s.trim().chars().take(300).collect::<String>();
    let (l, r): (Vec<String>, Vec<String>) = (left.iter().map(|s| cut(s)).collect(), right.iter().map(|s| cut(s)).collect());
    // the small bonus pairs unrelated lines by position when nothing better is on offer
    let pair: Vec<f32> = l.iter().flat_map(|a| r.iter().map(move |b| 0.01 + TextDiff::from_chars(a.as_str(), b.as_str()).ratio())).collect();
    let w = m + 1;
    let mut best = vec![0.0f32; (n + 1) * w];
    for i in 1..=n {
        for j in 1..=m {
            best[i * w + j] = (best[(i - 1) * w + j - 1] + pair[(i - 1) * m + j - 1]).max(best[(i - 1) * w + j]).max(best[i * w + j - 1]);
        }
    }
    let (mut i, mut j, mut out) = (n, m, Vec::new());
    while i > 0 || j > 0 {
        if i > 0 && j > 0 && best[i * w + j] == best[(i - 1) * w + j - 1] + pair[(i - 1) * m + j - 1] {
            (i, j) = (i - 1, j - 1);
            out.push((Some(i), Some(j)));
        } else if j > 0 && (i == 0 || best[i * w + j] == best[i * w + j - 1]) {
            j -= 1;
            out.push((None, Some(j)));
        } else {
            i -= 1;
            out.push((Some(i), None));
        }
    }
    out.reverse();
    out
}

/// Contiguous runs of differing rows, as row index ranges.
pub fn hunks(rows: &[Row]) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut start: Option<usize> = None;
    for (i, r) in rows.iter().enumerate() {
        if r.kind != RowKind::Same {
            if start.is_none() {
                start = Some(i);
            }
        } else if let Some(s) = start.take() {
            out.push(s..i);
        }
    }
    if let Some(s) = start {
        out.push(s..rows.len());
    }
    out
}

/// Character ranges (in chars, not bytes) that differ between two lines.
pub fn inline_diff(a: &str, b: &str) -> (Vec<Range<usize>>, Vec<Range<usize>>) {
    let diff = TextDiff::configure().algorithm(Algorithm::Myers).diff_chars(a, b);
    let mut la = Vec::new();
    let mut lb = Vec::new();
    for op in diff.ops() {
        match *op {
            DiffOp::Equal { .. } => {}
            DiffOp::Delete { old_index, old_len, .. } => la.push(old_index..old_index + old_len),
            DiffOp::Insert { new_index, new_len, .. } => lb.push(new_index..new_index + new_len),
            DiffOp::Replace { old_index, old_len, new_index, new_len } => {
                la.push(old_index..old_index + old_len);
                lb.push(new_index..new_index + new_len);
            }
        }
    }
    (la, lb)
}

/// Statistics for a set of rows.
#[derive(Default, Clone, Copy, Debug)]
pub struct Stats {
    pub same: usize,
    pub unimportant: usize,
    pub changed: usize,
    pub left_only: usize,
    pub right_only: usize,
}

pub fn stats(rows: &[Row]) -> Stats {
    let mut s = Stats::default();
    for r in rows {
        match r.kind {
            RowKind::Same => s.same += 1,
            RowKind::Unimportant => s.unimportant += 1,
            RowKind::Changed => s.changed += 1,
            RowKind::LeftOnly => s.left_only += 1,
            RowKind::RightOnly => s.right_only += 1,
        }
    }
    s
}

// ---------------------------------------------------------------- three-way merge

#[derive(Clone, Debug)]
pub enum MergeChunk {
    /// Unchanged on both sides.
    Common(Vec<String>),
    /// Changed on one side only, or changed identically on both.
    Resolved { lines: Vec<String>, base: Vec<String>, side: Side },
    Conflict { base: Vec<String>, left: Vec<String>, right: Vec<String> },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    Left,
    Right,
    Both,
}

struct Change {
    b0: usize,
    b1: usize,
    lines: Vec<String>,
}

fn changes(base: &[String], other: &[String]) -> Vec<Change> {
    let mut out = Vec::new();
    for op in capture_diff_slices(Algorithm::Myers, base, other) {
        match op {
            DiffOp::Equal { .. } => {}
            DiffOp::Delete { old_index, old_len, .. } => {
                out.push(Change { b0: old_index, b1: old_index + old_len, lines: vec![] })
            }
            DiffOp::Insert { old_index, new_index, new_len } => out.push(Change {
                b0: old_index,
                b1: old_index,
                lines: other[new_index..new_index + new_len].to_vec(),
            }),
            DiffOp::Replace { old_index, old_len, new_index, new_len } => out.push(Change {
                b0: old_index,
                b1: old_index + old_len,
                lines: other[new_index..new_index + new_len].to_vec(),
            }),
        }
    }
    out
}

fn apply(base: &[String], s: usize, e: usize, ch: &[&Change]) -> Vec<String> {
    let mut out = Vec::new();
    let mut pos = s;
    for c in ch {
        out.extend_from_slice(&base[pos..c.b0]);
        out.extend(c.lines.iter().cloned());
        pos = c.b1;
    }
    out.extend_from_slice(&base[pos..e]);
    out
}

pub fn merge3(base: &[&str], left: &[&str], right: &[&str]) -> Vec<MergeChunk> {
    let b: Vec<String> = base.iter().map(|s| s.to_string()).collect();
    let l: Vec<String> = left.iter().map(|s| s.to_string()).collect();
    let r: Vec<String> = right.iter().map(|s| s.to_string()).collect();
    let cl = changes(&b, &l);
    let cr = changes(&b, &r);
    let (mut i, mut j) = (0usize, 0usize);
    let mut pos = 0usize;
    let mut out: Vec<MergeChunk> = Vec::new();
    while i < cl.len() || j < cr.len() {
        let next_l = cl.get(i).map(|c| c.b0);
        let next_r = cr.get(j).map(|c| c.b0);
        let s = match (next_l, next_r) {
            (Some(a), Some(c)) => a.min(c),
            (Some(a), None) => a,
            (None, Some(c)) => c,
            (None, None) => break,
        };
        if s > pos {
            out.push(MergeChunk::Common(b[pos..s].to_vec()));
        }
        // Grow the cluster of overlapping changes.
        let mut e = s;
        let (i0, j0) = (i, j);
        loop {
            let mut grew = false;
            if let Some(c) = cl.get(i) {
                if c.b0 < e || (c.b0 == s && e == s) || (c.b0 == s) {
                    e = e.max(c.b1);
                    i += 1;
                    grew = true;
                }
            }
            if let Some(c) = cr.get(j) {
                if c.b0 < e || (c.b0 == s && e == s) || (c.b0 == s) {
                    e = e.max(c.b1);
                    j += 1;
                    grew = true;
                }
            }
            if !grew {
                break;
            }
        }
        let lch: Vec<&Change> = cl[i0..i].iter().collect();
        let rch: Vec<&Change> = cr[j0..j].iter().collect();
        if rch.is_empty() {
            out.push(MergeChunk::Resolved { lines: apply(&b, s, e, &lch), base: b[s..e].to_vec(), side: Side::Left });
        } else if lch.is_empty() {
            out.push(MergeChunk::Resolved { lines: apply(&b, s, e, &rch), base: b[s..e].to_vec(), side: Side::Right });
        } else {
            let lt = apply(&b, s, e, &lch);
            let rt = apply(&b, s, e, &rch);
            if lt == rt {
                out.push(MergeChunk::Resolved { lines: lt, base: b[s..e].to_vec(), side: Side::Both });
            } else {
                out.push(MergeChunk::Conflict { base: b[s..e].to_vec(), left: lt, right: rt });
            }
        }
        pos = e;
    }
    if pos < b.len() {
        out.push(MergeChunk::Common(b[pos..].to_vec()));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aligns_changes() {
        let a = ["one", "two", "three"];
        let b = ["one", "TWO", "three", "four"];
        let rows = align_lines(&a, &b, &DiffOptions::default(), false);
        let s = stats(&rows);
        assert_eq!((s.same, s.changed, s.right_only), (2, 1, 1));
        assert_eq!(hunks(&rows).len(), 2);
    }

    #[test]
    fn ignored_case_is_a_minor_difference() {
        let o = DiffOptions { ignore_case: true, ..Default::default() };
        let rows = align_lines(&["Hello"], &["hELLO"], &o, false);
        assert_eq!(rows[0].kind, RowKind::Unimportant);
        assert_eq!(hunks(&rows).len(), 1, "it is still a difference to step to and copy");
        let hidden = DiffOptions { ignore_unimportant: true, ..o };
        let rows = align_lines(&["Hello"], &["hELLO"], &hidden, false);
        assert!(rows[0].kind == RowKind::Same && hunks(&rows).is_empty());
        let rows = align_lines(&["Hello"], &["hELLO"], &DiffOptions::default(), false);
        assert_eq!(rows[0].kind, RowKind::Changed);
    }

    #[test]
    fn stray_spacing_is_minor_by_default() {
        let rows = align_lines(&["a", "", "b"], &["a", "    ", "b  ", ""], &DiffOptions::default(), false);
        let kinds: Vec<RowKind> = rows.iter().map(|r| r.kind).collect();
        assert_eq!(kinds, [RowKind::Same, RowKind::Unimportant, RowKind::Unimportant, RowKind::Unimportant]);
    }

    #[test]
    fn a_replaced_block_lines_up_the_alike_lines() {
        let a = ["using Scope scope = Start(Mode.Send);", "scope.Set(Flags.Open, true);"];
        let b = ["using (var scope2 = Start(Mode.Send))", "{", "    scope2.Set(Flags.Open, true, false);", "}"];
        let rows = align_lines(&a, &b, &DiffOptions::default(), false);
        let got: Vec<(Option<usize>, Option<usize>)> = rows.iter().map(|r| (r.left, r.right)).collect();
        assert_eq!(got, [(Some(0), Some(0)), (None, Some(1)), (Some(1), Some(2)), (None, Some(3))]);
    }

    #[test]
    fn merge_clean_and_conflict() {
        let base = ["a", "b", "c", "d"];
        let left = ["a", "B", "c", "d"];
        let right = ["a", "b", "c", "D"];
        let m = merge3(&base, &left, &right);
        assert!(m.iter().all(|c| !matches!(c, MergeChunk::Conflict { .. })));
        let right2 = ["a", "X", "c", "d"];
        let m2 = merge3(&base, &left, &right2);
        assert!(m2.iter().any(|c| matches!(c, MergeChunk::Conflict { .. })));
    }

    #[test]
    fn inline_ranges() {
        let (a, b) = inline_diff("hello world", "hello brave world");
        assert!(a.is_empty());
        assert!(!b.is_empty());
    }

    #[test]
    fn splits_crlf() {
        assert_eq!(split_lines("a\r\nb\r\n"), vec!["a", "b"]);
        assert!(split_lines("").is_empty());
    }
}
