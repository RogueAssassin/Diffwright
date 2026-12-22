//! The table compare engine: read delimited text (CSV, TSV and friends) and line two tables up.
//!
//! Columns are matched by header name (or by position when there is no header row) and rows either by a key
//! column or, without one, by a line diff over the rows, so an inserted row does not shift every row after it.

use serde::{Deserialize, Serialize};
use similar::{capture_diff_slices_deadline, Algorithm, DiffOp};
use std::collections::{HashMap, VecDeque};

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(default)]
pub struct TableOpts {
    /// The first row names the columns.
    pub header: bool,
    /// Ignore spaces around a value.
    pub trim: bool,
    pub ignore_case: bool,
    /// Treat 1, 1.0 and 1e0 as the same number.
    pub numeric: bool,
}

impl Default for TableOpts {
    fn default() -> Self {
        Self { header: true, trim: false, ignore_case: false, numeric: false }
    }
}

pub const DELIMITERS: [(char, &str); 4] = [(',', "Comma"), ('\t', "Tab"), (';', "Semicolon"), ('|', "Bar")];

pub fn is_table_file(path: &str) -> bool {
    let p = path.to_ascii_lowercase();
    [".csv", ".tsv", ".tab", ".psv"].iter().any(|e| p.ends_with(e))
}

/// The most likely delimiter: the one that splits the first lines into the same number of cells.
pub fn detect_delimiter(text: &str) -> char {
    let lines: Vec<&str> = text.trim_start_matches('\u{feff}').lines().filter(|l| !l.trim().is_empty()).take(20).collect();
    let mut best = (',', 0usize);
    for (d, _) in DELIMITERS {
        let counts: Vec<usize> = lines.iter().map(|l| outside_quotes(l, d)).collect();
        let Some(&first) = counts.first() else { continue };
        let steady = first > 0 && counts.iter().all(|&c| c == first);
        let score = if steady { 10_000 + first } else { counts.iter().filter(|&&c| c > 0).count() };
        if score > best.1 {
            best = (d, score);
        }
    }
    best.0
}

fn outside_quotes(line: &str, d: char) -> usize {
    let mut q = false;
    let mut n = 0;
    for c in line.chars() {
        if c == '"' {
            q = !q;
        } else if c == d && !q {
            n += 1;
        }
    }
    n
}

/// Split text into rows of cells. Quotes may hold the delimiter, line breaks and doubled quotes; blank lines are
/// skipped.
pub fn parse(text: &str, delim: char) -> Vec<Vec<String>> {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.trim_start_matches('\u{feff}').chars().peekable();
    let mut quoted_any = false;
    let end_row = |rows: &mut Vec<Vec<String>>, row: &mut Vec<String>, field: &mut String, quoted_any: &mut bool| {
        row.push(std::mem::take(field));
        let blank = row.len() == 1 && row[0].is_empty() && !*quoted_any;
        *quoted_any = false;
        let r = std::mem::take(row);
        if !blank {
            rows.push(r);
        }
    };
    while let Some(c) = chars.next() {
        if quoted {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    quoted = false;
                }
            } else {
                field.push(c);
            }
        } else if c == '"' && field.is_empty() {
            quoted = true;
            quoted_any = true;
        } else if c == delim {
            row.push(std::mem::take(&mut field));
        } else if c == '\n' {
            end_row(&mut rows, &mut row, &mut field, &mut quoted_any);
        } else if c == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            end_row(&mut rows, &mut row, &mut field, &mut quoted_any);
        } else {
            field.push(c);
        }
    }
    if !field.is_empty() || !row.is_empty() {
        end_row(&mut rows, &mut row, &mut field, &mut quoted_any);
    }
    rows
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RowKind {
    Same,
    Changed,
    LeftOnly,
    RightOnly,
}

/// A column of the comparison: where it is in each table (None when a table does not have it).
#[derive(Clone, Debug)]
pub struct Column {
    pub name: String,
    pub left: Option<usize>,
    pub right: Option<usize>,
}

/// A row of the comparison: indexes into the two tables' rows (header row included).
#[derive(Clone, Debug)]
pub struct Row {
    pub kind: RowKind,
    pub left: Option<usize>,
    pub right: Option<usize>,
    /// For a changed row: which columns differ, in the order of `Comparison::columns`.
    pub diff: Vec<bool>,
}

#[derive(Default, Debug)]
pub struct Comparison {
    pub columns: Vec<Column>,
    pub rows: Vec<Row>,
    pub changed_cells: usize,
    counts: [usize; 4],
}

impl Comparison {
    pub fn count(&self, k: RowKind) -> usize {
        self.counts[k as usize]
    }
}

/// A, B, ... Z, AA, AB: the names of columns without a header row.
pub fn column_letters(mut i: usize) -> String {
    let mut s = Vec::new();
    loop {
        s.push(b'A' + (i % 26) as u8);
        if i < 26 {
            break;
        }
        i = i / 26 - 1;
    }
    s.reverse();
    String::from_utf8(s).unwrap_or_default()
}

fn norm(s: &str, o: &TableOpts) -> String {
    let s = if o.trim { s.trim() } else { s };
    let mut out = if o.ignore_case { s.to_lowercase() } else { s.to_string() };
    if o.numeric {
        let u = s.trim();
        let coded = u.trim_start_matches('-').len() > 1 && u.trim_start_matches('-').starts_with('0') && u.trim_start_matches('-').chars().nth(1).is_some_and(|c| c.is_ascii_digit());
        if let Ok(v) = u.parse::<f64>() {
            if v.is_finite() && v.abs() < 9e15 && !coded {
                out = format!("{v}");
            }
        }
    }
    out
}

fn width(t: &[Vec<String>]) -> usize {
    t.iter().map(|r| r.len()).max().unwrap_or(0)
}

fn build_columns(l: &[Vec<String>], r: &[Vec<String>], o: &TableOpts) -> Vec<Column> {
    if !o.header {
        let (lw, rw) = (width(l), width(r));
        return (0..lw.max(rw)).map(|i| Column { name: column_letters(i), left: (i < lw).then_some(i), right: (i < rw).then_some(i) }).collect();
    }
    let lh: &[String] = l.first().map(|v| v.as_slice()).unwrap_or(&[]);
    let rh: &[String] = r.first().map(|v| v.as_slice()).unwrap_or(&[]);
    let mut used = vec![false; rh.len()];
    let mut cols = Vec::new();
    for (i, name) in lh.iter().enumerate() {
        let want = norm(name, &TableOpts { numeric: false, ..*o });
        let hit = (0..rh.len()).find(|&j| !used[j] && norm(&rh[j], &TableOpts { numeric: false, ..*o }) == want);
        if let Some(j) = hit {
            used[j] = true;
        }
        cols.push(Column { name: name.clone(), left: Some(i), right: hit });
    }
    for (j, name) in rh.iter().enumerate() {
        if !used[j] {
            cols.push(Column { name: name.clone(), left: None, right: Some(j) });
        }
    }
    cols
}

fn cell<'a>(t: &'a [Vec<String>], row: usize, col: Option<usize>) -> Option<&'a str> {
    col.and_then(|c| t.get(row).and_then(|r| r.get(c))).map(|s| s.as_str())
}

fn pair(l: &[Vec<String>], r: &[Vec<String>], li: usize, ri: usize, cols: &[Column], o: &TableOpts) -> Row {
    let diff: Vec<bool> = cols
        .iter()
        .map(|c| match (c.left, c.right) {
            (Some(_), Some(_)) => norm(cell(l, li, c.left).unwrap_or(""), o) != norm(cell(r, ri, c.right).unwrap_or(""), o),
            _ => false,
        })
        .collect();
    let changed = diff.iter().any(|&d| d);
    Row { kind: if changed { RowKind::Changed } else { RowKind::Same }, left: Some(li), right: Some(ri), diff: if changed { diff } else { Vec::new() } }
}

/// Line the two tables up. `key` names a column (by the names in `Comparison::columns`) whose values identify
/// rows; with None, or a name that is not in both tables, rows are lined up like lines of text.
pub fn compare(l: &[Vec<String>], r: &[Vec<String>], o: &TableOpts, key: Option<&str>) -> Comparison {
    let columns = build_columns(l, r, o);
    let skip = usize::from(o.header);
    let (ln, rn) = (l.len(), r.len());
    let key_col = key.and_then(|k| columns.iter().find(|c| c.name == k && c.left.is_some() && c.right.is_some()));
    let mut rows: Vec<Row> = Vec::new();

    if let Some(kc) = key_col {
        let mut by_key: HashMap<String, VecDeque<usize>> = HashMap::new();
        for ri in skip..rn {
            by_key.entry(norm(cell(r, ri, kc.right).unwrap_or(""), o)).or_default().push_back(ri);
        }
        let mut matched_right = vec![None::<usize>; rn];
        for li in skip..ln {
            let k = norm(cell(l, li, kc.left).unwrap_or(""), o);
            match by_key.get_mut(&k).and_then(|q| q.pop_front()) {
                Some(ri) => {
                    matched_right[ri] = Some(rows.len());
                    rows.push(pair(l, r, li, ri, &columns, o));
                }
                None => rows.push(Row { kind: RowKind::LeftOnly, left: Some(li), right: None, diff: Vec::new() }),
            }
        }
        // right-only rows go after the left row their neighbour matched
        let mut after: Vec<Vec<usize>> = vec![Vec::new(); rows.len() + 1];
        let mut anchor = 0usize;
        for ri in skip..rn {
            match matched_right[ri] {
                Some(pos) => anchor = pos + 1,
                None => after[anchor].push(ri),
            }
        }
        let mut out = Vec::with_capacity(rows.len());
        let right_only = |ri: usize| Row { kind: RowKind::RightOnly, left: None, right: Some(ri), diff: Vec::new() };
        out.extend(after[0].iter().map(|&ri| right_only(ri)));
        for (i, row) in rows.into_iter().enumerate() {
            out.push(row);
            out.extend(after[i + 1].iter().map(|&ri| right_only(ri)));
        }
        rows = out;
    } else {
        let shared: Vec<&Column> = columns.iter().filter(|c| c.left.is_some() && c.right.is_some()).collect();
        let sig = |t: &[Vec<String>], i: usize, left: bool| -> String {
            shared.iter().map(|c| norm(cell(t, i, if left { c.left } else { c.right }).unwrap_or(""), o)).collect::<Vec<_>>().join("\u{1f}")
        };
        if shared.is_empty() {
            // nothing to line rows up on: every row is its own side's
            rows.extend((skip..ln).map(|li| Row { kind: RowKind::LeftOnly, left: Some(li), right: None, diff: Vec::new() }));
            rows.extend((skip..rn).map(|ri| Row { kind: RowKind::RightOnly, left: None, right: Some(ri), diff: Vec::new() }));
            let counts = [0, 0, ln.saturating_sub(skip), rn.saturating_sub(skip)];
            return Comparison { columns, rows, changed_cells: 0, counts };
        }
        let ls: Vec<String> = (skip..ln).map(|i| sig(l, i, true)).collect();
        let rs: Vec<String> = (skip..rn).map(|i| sig(r, i, false)).collect();
        let only_left = |li: usize| Row { kind: RowKind::LeftOnly, left: Some(li), right: None, diff: Vec::new() };
        let only_right = |ri: usize| Row { kind: RowKind::RightOnly, left: None, right: Some(ri), diff: Vec::new() };
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        for op in capture_diff_slices_deadline(Algorithm::Myers, &ls, &rs, Some(deadline)) {
            match op {
                DiffOp::Equal { old_index, new_index, len } => {
                    for k in 0..len {
                        rows.push(pair(l, r, old_index + k + skip, new_index + k + skip, &columns, o));
                    }
                }
                DiffOp::Delete { old_index, old_len, .. } => rows.extend((0..old_len).map(|k| only_left(old_index + k + skip))),
                DiffOp::Insert { new_index, new_len, .. } => rows.extend((0..new_len).map(|k| only_right(new_index + k + skip))),
                DiffOp::Replace { old_index, old_len, new_index, new_len } => {
                    let both = old_len.min(new_len);
                    for k in 0..both {
                        rows.push(pair(l, r, old_index + k + skip, new_index + k + skip, &columns, o));
                    }
                    rows.extend((both..old_len).map(|k| only_left(old_index + k + skip)));
                    rows.extend((both..new_len).map(|k| only_right(new_index + k + skip)));
                }
            }
        }
    }
    let changed_cells = rows.iter().map(|r| r.diff.iter().filter(|&&d| d).count()).sum();
    let mut counts = [0; 4];
    for r in &rows {
        counts[r.kind as usize] += 1;
    }
    Comparison { columns, rows, changed_cells, counts }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(s: &str) -> Vec<Vec<String>> {
        parse(s, ',')
    }
    fn kinds(c: &Comparison) -> Vec<RowKind> {
        c.rows.iter().map(|r| r.kind).collect()
    }

    #[test]
    fn parses_quotes_line_breaks_and_blank_lines() {
        let rows = parse("\u{feff}a,\"b,1\",\"say \"\"hi\"\"\"\r\n\r\nx,\"two\nlines\",\n", ',');
        assert_eq!(rows, vec![vec!["a", "b,1", "say \"hi\""], vec!["x", "two\nlines", ""]]);
        assert_eq!(parse("a,b", ','), vec![vec!["a", "b"]], "no final newline");
        assert!(parse("", ',').is_empty());
    }

    #[test]
    fn detects_the_delimiter() {
        assert_eq!(detect_delimiter("a;b;c\n1;2;3\n"), ';');
        assert_eq!(detect_delimiter("a\tb\n1\t2\n"), '\t');
        assert_eq!(detect_delimiter("a,b\n\"x;y;z\",2\n"), ',');
        assert_eq!(detect_delimiter("just words\n"), ',');
    }

    #[test]
    fn names_columns_like_a_spreadsheet() {
        assert_eq!(column_letters(0), "A");
        assert_eq!(column_letters(25), "Z");
        assert_eq!(column_letters(26), "AA");
        assert_eq!(column_letters(27), "AB");
        assert_eq!(column_letters(701), "ZZ");
        assert_eq!(column_letters(702), "AAA");
    }

    #[test]
    fn columns_match_by_header_name_in_any_order() {
        let c = compare(&t("id,name,age\n1,Ann,30\n"), &t("age,id,city\n30,1,Perth\n"), &TableOpts::default(), None);
        let names: Vec<_> = c.columns.iter().map(|c| (c.name.as_str(), c.left.is_some(), c.right.is_some())).collect();
        assert_eq!(names, vec![("id", true, true), ("name", true, false), ("age", true, true), ("city", false, true)]);
        assert_eq!(kinds(&c), vec![RowKind::Same], "columns on one side only do not count as changes");
    }

    #[test]
    fn rows_line_up_without_a_key() {
        let l = t("k,v\na,1\nb,2\nc,3\n");
        let r = t("k,v\na,1\nnew,9\nb,2\nc,4\n");
        let c = compare(&l, &r, &TableOpts::default(), None);
        assert_eq!(kinds(&c), vec![RowKind::Same, RowKind::RightOnly, RowKind::Same, RowKind::Changed]);
        assert_eq!(c.changed_cells, 1);
        let ch = &c.rows[3];
        assert_eq!((ch.left, ch.right, ch.diff.clone()), (Some(3), Some(4), vec![false, true]));
    }

    #[test]
    fn a_key_column_matches_moved_rows_and_places_new_ones() {
        let l = t("id,v\n1,a\n2,b\n3,c\n");
        let r = t("id,v\n3,c\n1,A\n4,d\n2,b\n");
        let c = compare(&l, &r, &TableOpts::default(), Some("id"));
        // id 1 changed; id 4 sat after id 1 on the right, so it follows id 1; ids 2 and 3 are unchanged
        assert_eq!(kinds(&c), vec![RowKind::Changed, RowKind::RightOnly, RowKind::Same, RowKind::Same]);
        assert_eq!(c.rows.iter().map(|r| r.right).collect::<Vec<_>>(), vec![Some(2), Some(3), Some(4), Some(1)]);
    }
    #[test]
    fn left_only_rows_and_duplicate_keys() {
        let c = compare(&t("id\n1\n1\n2\n"), &t("id\n1\n"), &TableOpts::default(), Some("id"));
        assert_eq!(kinds(&c), vec![RowKind::Same, RowKind::LeftOnly, RowKind::LeftOnly]);
        // a key that is not in both tables falls back to lining rows up
        let c = compare(&t("a\n1\n"), &t("a\n1\n"), &TableOpts::default(), Some("zzz"));
        assert_eq!(kinds(&c), vec![RowKind::Same]);
    }

    #[test]
    fn the_rules_decide_what_is_a_difference() {
        let (l, r) = (t("v\n Abc \n1.0\n"), t("v\nabc\n1\n"));
        let plain = compare(&l, &r, &TableOpts::default(), None);
        assert_eq!(plain.changed_cells, 2);
        let loose = compare(&l, &r, &TableOpts { trim: true, ignore_case: true, numeric: true, ..Default::default() }, None);
        assert_eq!(loose.changed_cells, 0);
        let no_num = compare(&l, &r, &TableOpts { trim: true, ignore_case: true, ..Default::default() }, None);
        assert_eq!(no_num.changed_cells, 1, "1.0 and 1 differ unless numbers are compared as numbers");
    }

    #[test]
    fn edge_cases_from_review() {
        // tables that share no column are all differences, not "no differences"
        let c = compare(&t("a\n1\n2\n"), &t("b\nx\ny\n"), &TableOpts::default(), None);
        assert_eq!(kinds(&c), vec![RowKind::LeftOnly, RowKind::LeftOnly, RowKind::RightOnly, RowKind::RightOnly]);
        assert_eq!((c.count(RowKind::LeftOnly), c.count(RowKind::RightOnly)), (2, 2));
        // long ids and codes with leading zeros are not folded into numbers
        let n = TableOpts { numeric: true, ..Default::default() };
        assert_eq!(compare(&t("id\n12345678901234567890\n"), &t("id\n12345678901234567891\n"), &n, None).changed_cells, 1);
        assert_eq!(compare(&t("z\n007\n"), &t("z\n7\n"), &n, None).changed_cells, 1);
        assert_eq!(compare(&t("z\n-1.50\n"), &t("z\n-1.5\n"), &n, None).changed_cells, 0);
        // a quoted empty cell is a row; a blank line is not
        assert_eq!(parse("a\n\"\"\nb\n\n", ',').len(), 3);
        // empty files and ragged rows do not panic
        assert!(compare(&[], &[], &TableOpts::default(), None).rows.is_empty());
        let c = compare(&t("a,b\n1\n"), &t("a,b\n1,2\n"), &TableOpts::default(), None);
        assert_eq!(kinds(&c), vec![RowKind::Changed]);
        let c = compare(&t("a\n1\n"), &[], &TableOpts::default(), None);
        assert_eq!(kinds(&c), vec![RowKind::LeftOnly]);
    }

    #[test]
    fn without_a_header_columns_go_by_position() {
        let o = TableOpts { header: false, ..Default::default() };
        let c = compare(&t("a,b\n"), &t("a,x,y\n"), &o, None);
        assert_eq!(c.columns.iter().map(|c| c.name.clone()).collect::<Vec<_>>(), vec!["A", "B", "C"]);
        assert_eq!(c.count(RowKind::Changed), 1, "only the shared columns A and B are compared, and B differs");
    }
}
