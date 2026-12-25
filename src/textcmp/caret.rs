//! The typing cursor in Text Compare: click into either side and edit it where it is shown.

use super::TextTab;
use crate::Cmd;
use eframe::egui::{Event, Key, Modifiers};
use std::ops::Range;

/// A place in one side's text: line, then character within the line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Pos {
    pub line: usize,
    pub col: usize,
}

#[derive(Clone, Copy, Debug)]
pub struct Caret {
    pub right: bool,
    pub at: Pos,
    /// The other end of the selection; the same as `at` when nothing is selected.
    pub anchor: Pos,
    /// The column that moving up and down tries to stay in.
    want: Option<usize>,
}

impl Caret {
    pub fn new(right: bool, at: Pos) -> Self {
        Self { right, at, anchor: at, want: None }
    }

    /// The selection, start first, or nothing when it is empty.
    pub fn selection(&self) -> Option<(Pos, Pos)> {
        (self.at != self.anchor).then(|| (self.at.min(self.anchor), self.at.max(self.anchor)))
    }

    /// The characters of this line that are selected; the end is one past the text when the line break is too.
    pub fn selected_in(&self, line: usize, len: usize) -> Option<Range<usize>> {
        let (a, b) = self.selection()?;
        if line < a.line || line > b.line {
            return None;
        }
        let from = if line == a.line { a.col } else { 0 };
        let to = if line == b.line { b.col } else { len + 1 };
        (from < to).then_some(from..to)
    }

    pub fn move_to(&mut self, at: Pos, select: bool) {
        self.at = at;
        if !select {
            self.anchor = at;
        }
        self.want = None;
    }
}

fn len(s: &str) -> usize {
    s.chars().count()
}

/// The byte where character `col` starts.
fn byte(s: &str, col: usize) -> usize {
    s.char_indices().nth(col).map_or(s.len(), |(i, _)| i)
}

/// Where a place in a line lands once tabs are drawn as `tab` columns.
pub fn drawn_col(line: &str, col: usize, tab: usize) -> usize {
    col + line.chars().take(col).filter(|&c| c == '\t').count() * tab.saturating_sub(1)
}

/// The place in the line nearest to a drawn column.
pub fn text_col(line: &str, drawn: usize, tab: usize) -> usize {
    let mut x = 0;
    for (i, c) in line.chars().enumerate() {
        let w = if c == '\t' { tab.max(1) } else { 1 };
        if drawn < x + w.div_ceil(2) {
            return i;
        }
        x += w;
    }
    len(line)
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The word (or run of spaces, or single mark) around a place, for double-click.
pub fn word_at(line: &str, col: usize) -> Range<usize> {
    let chars: Vec<char> = line.chars().collect();
    let Some(&c) = chars.get(col).or_else(|| chars.last()) else { return 0..0 };
    let col = col.min(chars.len() - 1);
    let same = |d: char| if is_word(c) { is_word(d) } else { c.is_whitespace() && d.is_whitespace() };
    let mut a = col;
    let mut b = col + 1;
    while a > 0 && same(chars[a - 1]) {
        a -= 1;
    }
    while b < chars.len() && same(chars[b]) {
        b += 1;
    }
    a..b
}

/// The next (or previous) place a word starts, within the line.
fn word_step(line: &str, col: usize, forward: bool) -> usize {
    let chars: Vec<char> = line.chars().collect();
    let mut i = col.min(chars.len());
    if forward {
        while i < chars.len() && is_word(chars[i]) {
            i += 1;
        }
        while i < chars.len() && !is_word(chars[i]) {
            i += 1;
        }
    } else {
        while i > 0 && !is_word(chars[i - 1]) {
            i -= 1;
        }
        while i > 0 && is_word(chars[i - 1]) {
            i -= 1;
        }
    }
    i
}

/// The text between two places, with a line break between lines.
pub fn text_between(lines: &[String], a: Pos, b: Pos) -> String {
    if a.line == b.line {
        let s = &lines[a.line];
        return s[byte(s, a.col)..byte(s, b.col)].to_string();
    }
    let first = &lines[a.line];
    let mut out = first[byte(first, a.col)..].to_string();
    for l in &lines[a.line + 1..b.line] {
        out.push('\n');
        out.push_str(l);
    }
    let last = &lines[b.line];
    out.push('\n');
    out.push_str(&last[..byte(last, b.col)]);
    out
}

/// Puts `text` in place of what lies between two places, and says where the new text ends.
pub fn replace(lines: &mut Vec<String>, a: Pos, b: Pos, text: &str) -> Pos {
    let head = lines[a.line][..byte(&lines[a.line], a.col)].to_string();
    let tail = lines[b.line][byte(&lines[b.line], b.col)..].to_string();
    let mut new: Vec<String> = text.split('\n').map(|s| s.strip_suffix('\r').unwrap_or(s).to_string()).collect();
    new[0].insert_str(0, &head);
    let last = new.len() - 1;
    let end = Pos { line: a.line + last, col: len(&new[last]) };
    new[last].push_str(&tail);
    lines.splice(a.line..=b.line, new);
    end
}

impl TextTab {
    fn lines(&self, right: bool) -> &[String] {
        if right { &self.rl } else { &self.ll }
    }

    /// The cursor, pulled back inside the text if the text has changed under it.
    pub(super) fn fix_caret(&mut self) {
        let Some(mut c) = self.caret.take() else { return };
        let lines = self.lines(c.right);
        if lines.is_empty() {
            return;
        }
        for p in [&mut c.at, &mut c.anchor] {
            p.line = p.line.min(lines.len() - 1);
            p.col = p.col.min(len(&lines[p.line]));
        }
        self.caret = Some(c);
    }

    /// The row on screen that shows a line.
    pub(super) fn row_of(&self, right: bool, line: usize) -> Option<usize> {
        self.rows.iter().position(|r| if right { r.right } else { r.left } == Some(line))
    }

    /// After the cursor moves: the panes under the text show its line, and the view follows it.
    pub(super) fn caret_moved(&mut self) {
        let Some(c) = self.caret else { return };
        let Some(row) = self.row_of(c.right, c.at.line) else { return };
        self.sel_row = row;
        if let Some(h) = self.hunks.iter().position(|h| h.contains(&row)) {
            self.cur = h;
        }
        self.follow = true;
    }

    /// Changes the text under the cursor. Typing along one line is undone in one step.
    fn change(&mut self, a: Pos, b: Pos, text: &str, typed: bool) {
        let Some(c) = self.caret else { return };
        if !self.writable(c.right) {
            return;
        }
        let here = (c.right, a.line);
        if !typed || self.typing != Some(here) || self.undo.is_empty() {
            self.snapshot();
        }
        self.redo.clear();
        let mut lines = self.side_lines(c.right);
        let end = replace(&mut lines, a, b, text);
        self.set_lines(c.right, lines);
        self.typing = typed.then_some((c.right, end.line));
        self.caret = Some(Caret::new(c.right, end));
        self.fix_caret();
        self.caret_moved();
    }

    /// Types or pastes over the selection.
    pub(super) fn type_text(&mut self, text: &str, typed: bool) {
        let Some(c) = self.caret else { return };
        let (a, b) = c.selection().unwrap_or((c.at, c.at));
        self.change(a, b, text, typed && !text.contains('\n'));
    }

    fn new_line(&mut self) {
        let Some(c) = self.caret else { return };
        let (a, _) = c.selection().unwrap_or((c.at, c.at));
        let indent: String = match self.lines(c.right).get(a.line) {
            Some(l) if self.auto_indent => l.chars().take(a.col).take_while(|ch| *ch == ' ' || *ch == '\t').collect(),
            _ => String::new(),
        };
        self.type_text(&format!("\n{indent}"), false);
    }

    fn erase(&mut self, forward: bool, word: bool) {
        let Some(c) = self.caret else { return };
        if let Some((a, b)) = c.selection() {
            return self.change(a, b, "", false);
        }
        let lines = self.lines(c.right);
        let Some(line) = lines.get(c.at.line) else { return };
        let p = c.at;
        let other = if forward {
            if p.col < len(line) {
                Pos { col: if word { word_step(line, p.col, true) } else { p.col + 1 }, ..p }
            } else if p.line + 1 < lines.len() {
                Pos { line: p.line + 1, col: 0 }
            } else {
                return;
            }
        } else if p.col > 0 {
            Pos { col: if word { word_step(line, p.col, false) } else { p.col - 1 }, ..p }
        } else if p.line > 0 {
            Pos { line: p.line - 1, col: len(&lines[p.line - 1]) }
        } else {
            return;
        };
        let typed = !word && other.line == p.line;
        self.change(p.min(other), p.max(other), "", typed);
    }

    pub(super) fn selected_text(&self) -> Option<String> {
        let c = self.caret?;
        let (a, b) = c.selection()?;
        Some(text_between(self.lines(c.right), a, b))
    }

    /// The line `by` rows up or down from the cursor that exists on its side and is on show.
    fn line_away(&self, by: isize) -> usize {
        let Some(c) = self.caret else { return 0 };
        let view = self.view_indices();
        let row = self.row_of(c.right, c.at.line).unwrap_or(0);
        let mut i = view.partition_point(|&v| v < row);
        let mut line = c.at.line;
        let mut left = by.unsigned_abs();
        while left > 0 {
            let next = if by < 0 { i.checked_sub(1) } else { Some(i + 1) };
            let Some(n) = next.filter(|&n| n < view.len()) else { break };
            i = n;
            let r = self.rows[view[i]];
            if let Some(l) = if c.right { r.right } else { r.left } {
                line = l;
                left -= 1;
            }
        }
        line
    }

    fn step(&mut self, key: Key, m: Modifiers, page: usize) {
        let Some(mut c) = self.caret else { return };
        let lines = self.lines(c.right);
        let Some(line) = lines.get(c.at.line) else { return };
        let p = c.at;
        let select = m.shift;
        let vertical = |by: isize| {
            let want = c.want.unwrap_or_else(|| drawn_col(line, p.col, self.tab[c.right as usize]));
            let to = self.line_away(by);
            (Pos { line: to, col: text_col(&lines[to], want, self.tab[c.right as usize]) }, Some(want))
        };
        let (to, want) = match key {
            Key::ArrowLeft => match c.selection() {
                Some((a, _)) if !select => (a, None),
                _ if p.col > 0 => (Pos { col: if m.command { word_step(line, p.col, false) } else { p.col - 1 }, ..p }, None),
                _ if p.line > 0 => (Pos { line: p.line - 1, col: len(&lines[p.line - 1]) }, None),
                _ => (p, None),
            },
            Key::ArrowRight => match c.selection() {
                Some((_, b)) if !select => (b, None),
                _ if p.col < len(line) => (Pos { col: if m.command { word_step(line, p.col, true) } else { p.col + 1 }, ..p }, None),
                _ if p.line + 1 < lines.len() => (Pos { line: p.line + 1, col: 0 }, None),
                _ => (p, None),
            },
            Key::ArrowUp => vertical(-1),
            Key::ArrowDown => vertical(1),
            Key::PageUp => vertical(-(page.max(1) as isize)),
            Key::PageDown => vertical(page.max(1) as isize),
            Key::Home if m.command => (Pos::default(), None),
            Key::End if m.command => (Pos { line: lines.len() - 1, col: len(&lines[lines.len() - 1]) }, None),
            Key::Home => {
                // first to where the text starts, then to the margin
                let indent = line.chars().take_while(|ch| ch.is_whitespace()).count();
                (Pos { col: if p.col == indent { 0 } else { indent }, ..p }, None)
            }
            Key::End => (Pos { col: len(line), ..p }, None),
            _ => return,
        };
        c.move_to(to, select);
        c.want = want;
        self.caret = Some(c);
        self.typing = None;
        self.caret_moved();
    }

    /// One input event while the text has the keyboard. Gives back text to put on the clipboard.
    pub(super) fn caret_event(&mut self, ev: &Event, page: usize) -> Option<String> {
        let c = self.caret?;
        match ev {
            Event::Text(t) => self.type_text(t, true),
            Event::Paste(t) => self.type_text(t, false),
            Event::Copy => return self.selected_text(),
            Event::Cut => {
                let cut = self.selected_text();
                if cut.is_some() && !self.lossy[c.right as usize] {
                    self.erase(false, false);
                }
                return cut;
            }
            Event::Key { key, pressed: true, modifiers: m, .. } if !m.alt => match key {
                Key::Enter => self.new_line(),
                Key::Tab if !m.command && !m.shift => self.type_text("\t", true),
                Key::Backspace => self.erase(false, m.command),
                Key::Delete => self.erase(true, m.command),
                Key::Escape => self.caret = None,
                Key::A if m.command => {
                    let lines = self.lines(c.right);
                    if let Some(last) = lines.len().checked_sub(1) {
                        let end = Pos { line: last, col: len(&lines[last]) };
                        self.caret = Some(Caret { anchor: Pos::default(), ..Caret::new(c.right, end) });
                    }
                }
                Key::Z if m.command => self.pending.push(if m.shift { Cmd::Redo } else { Cmd::Undo }),
                Key::Y if m.command => self.pending.push(Cmd::Redo),
                _ => self.step(*key, *m, page),
            },
            _ => {}
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diff::DiffOptions;

    fn tab(left: &str, right: &str) -> TextTab {
        TextTab::from_text(left, right, DiffOptions::default())
    }

    fn key(t: &mut TextTab, key: Key, modifiers: Modifiers) {
        t.caret_event(&Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }, 10);
    }

    fn put(t: &mut TextTab, right: bool, line: usize, col: usize) {
        t.caret = Some(Caret::new(right, Pos { line, col }));
    }

    #[test]
    fn typing_changes_the_side_clicked_and_undoes_in_one_step() {
        let mut t = tab("one\ntwo\n", "one\ntwo\n");
        put(&mut t, true, 1, 3);
        for ch in ["!", "?"] {
            t.caret_event(&Event::Text(ch.into()), 10);
        }
        assert_eq!(t.right, "one\ntwo!?\n");
        assert_eq!(t.left, "one\ntwo\n");
        assert!(t.right_dirty && !t.left_dirty);
        assert_eq!(t.hunks.len(), 1);
        t.undo_step(false);
        assert_eq!(t.right, "one\ntwo\n");
    }

    #[test]
    fn enter_and_backspace_split_and_join_lines() {
        let mut t = tab("  ab", "  ab");
        t.auto_indent = true;
        put(&mut t, false, 0, 3);
        key(&mut t, Key::Enter, Modifiers::NONE);
        assert_eq!(t.left, "  a\n  b");
        key(&mut t, Key::Backspace, Modifiers::NONE);
        key(&mut t, Key::Backspace, Modifiers::NONE);
        key(&mut t, Key::Backspace, Modifiers::NONE);
        assert_eq!(t.left, "  ab");
        // a new last line in a file with no final line break stays
        put(&mut t, false, 0, 4);
        t.auto_indent = false;
        key(&mut t, Key::Enter, Modifiers::NONE);
        assert_eq!(t.ll, ["  ab", ""]);
    }

    #[test]
    fn a_selection_across_lines_is_copied_cut_and_replaced() {
        let mut t = tab("alpha\nbeta\ngamma\n", "");
        put(&mut t, false, 0, 2);
        key(&mut t, Key::ArrowDown, Modifiers::SHIFT);
        key(&mut t, Key::ArrowDown, Modifiers::SHIFT);
        assert_eq!(t.caret_event(&Event::Copy, 10).as_deref(), Some("pha\nbeta\nga"));
        assert_eq!(t.caret_event(&Event::Cut, 10).as_deref(), Some("pha\nbeta\nga"));
        assert_eq!(t.left, "almma\n");
        t.caret_event(&Event::Paste("x\r\ny".into()), 10);
        assert_eq!(t.ll, ["alx", "ymma"]);
    }

    #[test]
    fn tabs_count_as_their_drawn_width() {
        assert_eq!(drawn_col("\t\tab", 3, 4), 9);
        assert_eq!(text_col("\t\tab", 9, 4), 3);
        assert_eq!(text_col("\t\tab", 1, 4), 0);
        assert_eq!(text_col("ab", 40, 4), 2);
        assert_eq!(word_at("let total = 1;", 6), 4..9);
    }

    #[test]
    fn a_side_that_is_not_utf_8_is_left_alone() {
        let mut t = tab("a\n", "b\n");
        t.lossy[1] = true;
        put(&mut t, true, 0, 1);
        t.caret_event(&Event::Text("z".into()), 10);
        assert_eq!(t.right, "b\n");
    }
}

#[cfg(test)]
mod view_tests {
    use super::*;
    use crate::diff::DiffOptions;
    use crate::{Env, util};
    use eframe::egui::{self, PointerButton, Pos2, Rect, Vec2};

    /// The view itself: a click puts the cursor in the side clicked, and keys then edit that side.
    #[test]
    fn clicking_the_text_and_typing_edits_it() {
        let ctx = egui::Context::default();
        crate::theme::load_fonts(&ctx);
        let env = Env { keys: Default::default(),
            pal: util::palette(true),
            font: 14.0,
            line_numbers: false,
            dark: true,
            recent: Default::default(),
            sessions: Vec::new(),
            recent_runs: Vec::new(),
            confirm: Default::default(),
            backups: Default::default(),
            auto_indent: true,
        };
        let mut t = TextTab::from_text("alpha\nbeta\n", "alpha\nbeta\n", DiffOptions::default());
        let mut time = 0.0;
        let mut frame = |t: &mut TextTab, events: Vec<Event>| {
            time += 1.0;
            let input = egui::RawInput { time: Some(time), events, screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 600.0))), ..Default::default() };
            ctx.run_ui(input, |ui| t.ui(ui, &env, &mut Vec::new())).textures_delta.clear();
        };
        frame(&mut t, vec![]);
        frame(&mut t, vec![]);
        let button = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        // walk down the right pane, well past the end of its text, until a click lands on a line
        let mut y = 20.0;
        while t.caret.is_none() && y < 500.0 {
            let at = Pos2::new(750.0, y);
            frame(&mut t, vec![Event::PointerMoved(at), button(at, true)]);
            frame(&mut t, vec![button(at, false)]);
            y += 4.0;
        }
        let c = t.caret.expect("no click reached the text");
        assert!(c.right);
        assert_eq!(c.at, Pos { line: 0, col: 5 });
        frame(&mut t, vec![Event::Text("!".into())]);
        frame(&mut t, vec![Event::Key { key: Key::ArrowDown, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }]);
        frame(&mut t, vec![Event::Text("?".into())]);
        assert_eq!(t.right, "alpha!\nbeta?\n");
        assert_eq!(t.left, "alpha\nbeta\n");
    }

    #[test]
    fn dragging_a_scroll_bar_moves_both_sides() {
        let ctx = egui::Context::default();
        crate::theme::load_fonts(&ctx);
        let env = Env { keys: Default::default(), pal: util::palette(true), font: 14.0, line_numbers: false, dark: true, recent: Default::default(), sessions: Vec::new(), recent_runs: Vec::new(), confirm: Default::default(), backups: Default::default(), auto_indent: true };
        let long = "word ".repeat(100);
        let mut t = TextTab::from_text(&long, &long, DiffOptions::default());
        let mut time = 0.0;
        let mut frame = |t: &mut TextTab, events: Vec<Event>| {
            time += 1.0;
            let input = egui::RawInput { time: Some(time), events, screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 600.0))), ..Default::default() };
            ctx.run_ui(input, |ui| t.ui(ui, &env, &mut Vec::new())).textures_delta.clear();
        };
        frame(&mut t, vec![]);
        frame(&mut t, vec![]);
        let button = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        // drag rightwards at each height from the bottom up until a bar answers
        let mut y = 590.0;
        while t.hscroll == 0.0 && y > 300.0 {
            let (from, to) = (Pos2::new(600.0, y), Pos2::new(700.0, y));
            frame(&mut t, vec![Event::PointerMoved(from), button(from, true)]);
            frame(&mut t, vec![Event::PointerMoved(to)]);
            frame(&mut t, vec![button(to, false)]);
            y -= 4.0;
        }
        assert!(t.hscroll > 0.0, "no scroll bar was found");
        assert!(t.caret.is_none(), "dragging the bar must not put the cursor in the text");
    }
}
