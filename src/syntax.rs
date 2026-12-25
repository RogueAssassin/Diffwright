//! Light syntax colouring for the text compare: keywords, strings, comments and numbers.
//!
//! This is a line tokenizer, not a parser. It knows the comment and string forms of a handful of common
//! language families, keeps one piece of state between lines (inside a `/* */` comment) and gets everything
//! else wrong in harmless ways: an unknown file type is simply shown in the plain text colour.

use eframe::egui::Color32;
use std::ops::Range;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    Plain,
    Rust,
    /// C, C++, C#, Java, JavaScript, TypeScript, Go, Kotlin, Swift and friends
    CLike,
    Python,
    /// Shell, INI, TOML, YAML, Makefile: `#` comments
    Script,
    Json,
}

impl Lang {
    pub const ALL: [Lang; 6] = [Lang::Plain, Lang::Rust, Lang::CLike, Lang::Python, Lang::Script, Lang::Json];

    pub fn name(self) -> &'static str {
        match self {
            Lang::Plain => "Plain text",
            Lang::Rust => "Rust",
            Lang::CLike => "C, C++, C#, Java, JavaScript",
            Lang::Python => "Python",
            Lang::Script => "Shell, TOML, YAML, INI",
            Lang::Json => "JSON",
        }
    }

    pub fn for_path(path: &str) -> Lang {
        if let Some(l) = crate::formats::syntax_for(path) {
            return l;
        }
        let ext = path.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
        match ext.as_str() {
            "rs" => Lang::Rust,
            "c" | "h" | "cc" | "cpp" | "cxx" | "hpp" | "hh" | "cs" | "java" | "js" | "mjs" | "jsx" | "ts" | "tsx" | "go" | "kt" | "swift" | "php" | "scala" | "dart" => Lang::CLike,
            "py" | "pyw" => Lang::Python,
            "sh" | "bash" | "zsh" | "ps1" | "toml" | "yml" | "yaml" | "ini" | "cfg" | "conf" | "mk" | "dockerfile" => Lang::Script,
            "json" | "jsonc" => Lang::Json,
            _ => Lang::Plain,
        }
    }

    fn keywords(self) -> &'static [&'static str] {
        match self {
            Lang::Rust => &[
                "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern", "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod",
                "move", "mut", "pub", "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true", "type", "unsafe", "use", "where", "while",
            ],
            Lang::CLike => &[
                "abstract", "as", "async", "auto", "await", "base", "bool", "break", "byte", "case", "catch", "char", "class", "const", "constexpr", "continue", "decimal", "default",
                "delegate", "do", "double", "else", "enum", "event", "export", "extends", "extern", "false", "final", "finally", "float", "for", "foreach", "from", "func", "function",
                "go", "goto", "if", "implements", "import", "in", "inline", "instanceof", "int", "interface", "internal", "is", "let", "lock", "long", "namespace", "new", "null",
                "nullptr", "object", "operator", "out", "override", "package", "params", "private", "protected", "public", "readonly", "ref", "return", "sealed", "short", "signed",
                "sizeof", "static", "string", "struct", "switch", "synchronized", "template", "this", "throw", "throws", "true", "try", "typedef", "typeof", "typename", "uint",
                "ulong", "union", "unsafe", "unsigned", "using", "var", "virtual", "void", "volatile", "while", "yield",
            ],
            Lang::Python => &[
                "and", "as", "assert", "async", "await", "break", "class", "continue", "def", "del", "elif", "else", "except", "False", "finally", "for", "from", "global", "if",
                "import", "in", "is", "lambda", "None", "nonlocal", "not", "or", "pass", "raise", "return", "True", "try", "while", "with", "yield",
            ],
            Lang::Script => &["if", "then", "else", "elif", "fi", "for", "while", "do", "done", "case", "esac", "function", "in", "return", "export", "local", "true", "false", "null"],
            Lang::Json => &["true", "false", "null"],
            Lang::Plain => &[],
        }
    }

    fn block_comments(self) -> bool {
        matches!(self, Lang::Rust | Lang::CLike)
    }

    fn line_comment(self) -> Option<&'static str> {
        match self {
            Lang::Rust | Lang::CLike => Some("//"),
            Lang::Python | Lang::Script => Some("#"),
            _ => None,
        }
    }

    fn single_quote_strings(self) -> bool {
        // a quote in Rust is as often a lifetime as a character, so it is left alone there
        matches!(self, Lang::CLike | Lang::Python | Lang::Script)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tok {
    Keyword,
    Str,
    Comment,
    Number,
}

/// Keywords stand out by weight, the way Beyond Compare shows them, not by colour.
pub fn bold(tok: Tok) -> bool {
    tok == Tok::Keyword
}

/// The colour a token is drawn in; None leaves it the colour of ordinary text.
pub fn color(tok: Tok, dark: bool) -> Option<Color32> {
    let c = Color32::from_rgb;
    Some(match (tok, dark) {
        (Tok::Keyword, true) => c(255, 255, 255),
        (Tok::Keyword, false) => c(0, 0, 0),
        (Tok::Str, true) => c(150, 186, 128),
        (Tok::Str, false) => c(40, 100, 30),
        (Tok::Comment, true) => c(116, 168, 96),
        (Tok::Comment, false) => c(20, 120, 20),
        (Tok::Number, _) => return None,
    })
}

/// For each line, whether it starts inside a `/* */` comment.
pub fn update_states(lang: Lang, lines: &[String], states: &mut Vec<bool>, was: &std::ops::Range<usize>, now: &std::ops::Range<usize>) {
    let start = was.start.min(states.len());
    let old = states.split_off(start);
    let mut inside = match old.first() {
        Some(&s) => s,
        None => start.checked_sub(1).is_some_and(|i| spans(lang, &lines[i], states[i]).1),
    };
    for (i, l) in lines.iter().enumerate().skip(start) {
        // past the edit, once a line starts as it did before, so do all the rest
        if i >= now.end {
            let rest = &old[(i - now.end + was.end - start).min(old.len())..];
            if rest.first() == Some(&inside) {
                states.extend_from_slice(rest);
                return;
            }
        }
        states.push(inside);
        inside = spans(lang, l, inside).1;
    }
}

pub fn block_states(lang: Lang, lines: &[String]) -> Vec<bool> {
    let mut out = Vec::with_capacity(lines.len());
    let mut inside = false;
    for l in lines {
        out.push(inside);
        inside = spans(lang, l, inside).1;
    }
    out
}

fn is_ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The coloured parts of one line, as ranges of characters, and whether a block comment is still open at its end.
pub fn spans(lang: Lang, line: &str, mut in_block: bool) -> (Vec<(Range<usize>, Tok)>, bool) {
    let mut out = Vec::new();
    if lang == Lang::Plain {
        return (out, false);
    }
    let ch: Vec<char> = line.chars().collect();
    let starts = |i: usize, s: &str| s.chars().enumerate().all(|(k, c)| ch.get(i + k) == Some(&c));
    let mut i = 0;
    while i < ch.len() {
        if in_block {
            let start = i;
            while i < ch.len() && !starts(i, "*/") {
                i += 1;
            }
            if i < ch.len() {
                i += 2;
                in_block = false;
            }
            out.push((start..i, Tok::Comment));
            continue;
        }
        let c = ch[i];
        if lang.block_comments() && starts(i, "/*") {
            in_block = true;
            let start = i;
            i += 2;
            while i < ch.len() && !starts(i, "*/") {
                i += 1;
            }
            if i < ch.len() {
                i += 2;
                in_block = false;
            }
            out.push((start..i, Tok::Comment));
        } else if lang.line_comment().is_some_and(|lc| starts(i, lc)) {
            out.push((i..ch.len(), Tok::Comment));
            i = ch.len();
        } else if c == '"' || (c == '\'' && lang.single_quote_strings()) {
            let start = i;
            i += 1;
            while i < ch.len() && ch[i] != c {
                if ch[i] == '\\' {
                    i += 1;
                }
                i += 1;
            }
            i = (i + 1).min(ch.len());
            out.push((start..i, Tok::Str));
        } else if c.is_ascii_digit() && (i == 0 || !is_ident(ch[i - 1])) {
            let start = i;
            while i < ch.len() && (ch[i].is_ascii_alphanumeric() || ch[i] == '_' || ch[i] == '.') {
                i += 1;
            }
            out.push((start..i, Tok::Number));
        } else if is_ident(c) {
            let start = i;
            while i < ch.len() && is_ident(ch[i]) {
                i += 1;
            }
            let word: String = ch[start..i].iter().collect();
            if lang.keywords().contains(&word.as_str()) {
                out.push((start..i, Tok::Keyword));
            }
        } else {
            i += 1;
        }
    }
    (out, in_block)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(lang: Lang, line: &str) -> Vec<(String, Tok)> {
        let ch: Vec<char> = line.chars().collect();
        spans(lang, line, false).0.into_iter().map(|(r, t)| (ch[r].iter().collect(), t)).collect()
    }

    #[test]
    fn picks_out_keywords_strings_numbers_and_comments() {
        let k = kinds(Lang::Rust, r#"let x = "hi"; // note 3"#);
        assert_eq!(k, vec![("let".into(), Tok::Keyword), ("\"hi\"".into(), Tok::Str), ("// note 3".into(), Tok::Comment)]);
        assert_eq!(kinds(Lang::CLike, "private int n = 0x1F;"), vec![("private".into(), Tok::Keyword), ("int".into(), Tok::Keyword), ("0x1F".into(), Tok::Number)]);
        assert_eq!(kinds(Lang::Python, "x = 'a#b'  # c"), vec![("'a#b'".into(), Tok::Str), ("# c".into(), Tok::Comment)]);
    }

    #[test]
    fn identifiers_that_contain_keywords_are_not_coloured() {
        assert!(kinds(Lang::Rust, "letter forward3 fn_name").is_empty());
    }

    #[test]
    fn block_comments_carry_over_lines() {
        let lines: Vec<String> = ["a /* start", "middle", "end */ b", "c"].iter().map(|s| s.to_string()).collect();
        assert_eq!(block_states(Lang::CLike, &lines), vec![false, true, true, false]);
        assert_eq!(block_states(Lang::Python, &lines), vec![false; 4], "Python has no block comments");
    }

    #[test]
    fn a_quote_in_a_string_can_be_escaped() {
        assert_eq!(kinds(Lang::CLike, r#"s = "a\"b" + 1"#).len(), 2);
    }

    #[test]
    fn picks_the_language_from_the_file_name() {
        assert_eq!(Lang::for_path(r"C:\x\SkinBox.cs"), Lang::CLike);
        assert_eq!(Lang::for_path("main.RS"), Lang::Rust);
        assert_eq!(Lang::for_path("notes.txt"), Lang::Plain);
        assert_eq!(Lang::for_path("noext"), Lang::Plain);
    }
}
