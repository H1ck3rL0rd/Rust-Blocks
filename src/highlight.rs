use crate::theme::Theme;
use eframe::egui::{text::LayoutJob, Color32, FontId, TextFormat};
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    Cpp,
    C,
    Rust,
    Plain,
}

impl Lang {
    pub fn of(path: Option<&Path>) -> Lang {
        let ext = path
            .and_then(|p| p.extension())
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .unwrap_or_default();
        match ext.as_str() {
            "cpp" | "cc" | "cxx" | "hpp" | "hh" | "hxx" | "h" | "ipp" => Lang::Cpp,
            "c" => Lang::C,
            "rs" => Lang::Rust,
            _ => Lang::Plain,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Lang::Cpp | Lang::C => "C/C++",
            Lang::Rust => "Rust",
            Lang::Plain => "Text",
        }
    }
}

const CPP_CONTROL: &[&str] = &[
    "if", "else", "for", "while", "do", "switch", "case", "default", "break", "continue", "return",
    "goto", "try", "catch", "throw", "co_return", "co_await", "co_yield",
];
const CPP_KEYWORDS: &[&str] = &[
    "using", "namespace", "class", "struct", "union", "enum", "typedef", "template", "typename",
    "const", "constexpr", "consteval", "constinit", "static", "extern", "inline", "virtual",
    "override", "final", "public", "private", "protected", "new", "delete", "this", "operator",
    "sizeof", "alignof", "auto", "void", "int", "long", "short", "char", "float", "double", "bool",
    "signed", "unsigned", "wchar_t", "char8_t", "char16_t", "char32_t", "true", "false", "nullptr",
    "mutable", "volatile", "explicit", "friend", "noexcept", "static_assert", "decltype",
    "register", "thread_local", "concept", "requires", "export", "import", "module", "asm",
];
const CPP_TYPES: &[&str] = &[
    "string", "vector", "map", "set", "unordered_map", "unordered_set", "multiset", "multimap",
    "pair", "tuple", "queue", "deque", "stack", "priority_queue", "array", "bitset", "size_t",
    "int8_t", "int16_t", "int32_t", "int64_t", "uint8_t", "uint16_t", "uint32_t", "uint64_t",
    "ios", "istream", "ostream", "ifstream", "ofstream", "stringstream", "optional", "variant",
    "shared_ptr", "unique_ptr", "function", "list", "FILE",
];
const RUST_CONTROL: &[&str] = &[
    "if", "else", "match", "for", "while", "loop", "break", "continue", "return",
];
const RUST_KEYWORDS: &[&str] = &[
    "fn", "let", "mut", "const", "static", "struct", "enum", "impl", "trait", "type", "use", "mod",
    "pub", "crate", "self", "super", "as", "in", "where", "move", "ref", "dyn", "unsafe", "extern",
    "async", "await", "true", "false",
];
const RUST_TYPES: &[&str] = &[
    "i8", "i16", "i32", "i64", "i128", "isize", "u8", "u16", "u32", "u64", "u128", "usize", "f32",
    "f64", "bool", "char", "str", "String", "Vec", "Option", "Result", "Box", "Some", "None", "Ok",
    "Err", "Self", "HashMap", "HashSet", "Rc", "Arc",
];

struct Painter<'a> {
    job: LayoutJob,
    text: &'a str,
    font: FontId,
    last: Option<(usize, Color32)>, // (start of pending run, colour)
    run_end: usize,
}

impl<'a> Painter<'a> {
    fn push(&mut self, a: usize, b: usize, color: Color32) {
        if a >= b {
            return;
        }
        match self.last {
            Some((s, c)) if c == color && self.run_end == a => {
                self.last = Some((s, c));
                self.run_end = b;
            }
            _ => {
                self.flush();
                self.last = Some((a, color));
                self.run_end = b;
            }
        }
    }
    fn flush(&mut self) {
        if let Some((s, c)) = self.last.take() {
            self.job.append(
                &self.text[s..self.run_end],
                0.0,
                TextFormat::simple(self.font.clone(), c),
            );
        }
    }
}

fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_' || b >= 0x80
}
fn is_ident(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b >= 0x80
}

pub fn layout(text: &str, lang: Lang, th: &Theme, font: FontId, wrap: f32) -> LayoutJob {
    let s = th.syntax;
    let mut p = Painter {
        job: LayoutJob::default(),
        text,
        font,
        last: None,
        run_end: 0,
    };
    p.job.wrap.max_width = wrap;
    if lang == Lang::Plain {
        p.push(0, text.len(), th.editor_fg);
        p.flush();
        return p.job;
    }

    let rust = lang == Lang::Rust;
    let (control, keywords, types) = if rust {
        (RUST_CONTROL, RUST_KEYWORDS, RUST_TYPES)
    } else {
        (CPP_CONTROL, CPP_KEYWORDS, CPP_TYPES)
    };

    let b = text.as_bytes();
    let n = b.len();
    let mut i = 0;
    let mut line_start = true; // only whitespace seen since last '\n'

    while i < n {
        let c = b[i];

        // newline / whitespace
        if c == b'\n' {
            p.push(i, i + 1, s.ident);
            i += 1;
            line_start = true;
            continue;
        }
        if c == b' ' || c == b'\t' || c == b'\r' {
            p.push(i, i + 1, s.ident);
            i += 1;
            continue;
        }

        // comments
        if c == b'/' && i + 1 < n && b[i + 1] == b'/' {
            let mut j = i;
            while j < n && b[j] != b'\n' {
                j += 1;
            }
            p.push(i, j, s.comment);
            i = j;
            line_start = false;
            continue;
        }
        if c == b'/' && i + 1 < n && b[i + 1] == b'*' {
            let mut j = i + 2;
            while j + 1 < n && !(b[j] == b'*' && b[j + 1] == b'/') {
                j += 1;
            }
            j = if j + 1 < n { j + 2 } else { n };
            p.push(i, j, s.comment);
            i = j;
            line_start = false;
            continue;
        }

        // preprocessor directive (C / C++)
        if !rust && c == b'#' && line_start {
            let mut j = i + 1;
            while j < n && (b[j] == b' ' || b[j] == b'\t') {
                j += 1;
            }
            let ws = j;
            while j < n && b[j].is_ascii_alphabetic() {
                j += 1;
            }
            let directive = &text[ws..j];
            p.push(i, j, s.preproc);
            i = j;
            line_start = false;
            if directive == "include" || directive == "import" {
                while i < n && (b[i] == b' ' || b[i] == b'\t') {
                    p.push(i, i + 1, s.ident);
                    i += 1;
                }
                if i < n && b[i] == b'<' {
                    let mut k = i;
                    while k < n && b[k] != b'>' && b[k] != b'\n' {
                        k += 1;
                    }
                    if k < n && b[k] == b'>' {
                        k += 1;
                    }
                    p.push(i, k, s.string);
                    i = k;
                }
            } else if directive == "define" || directive == "ifdef" || directive == "ifndef" {
                while i < n && (b[i] == b' ' || b[i] == b'\t') {
                    p.push(i, i + 1, s.ident);
                    i += 1;
                }
                let mut k = i;
                while k < n && is_ident(b[k]) {
                    k += 1;
                }
                p.push(i, k, s.macro_);
                i = k;
            }
            continue;
        }
        line_start = false;

        // string literal
        if c == b'"' {
            let mut j = i + 1;
            while j < n && b[j] != b'"' && b[j] != b'\n' {
                if b[j] == b'\\' && j + 1 < n && b[j + 1] != b'\n' {
                    j += 1;
                }
                j += 1;
            }
            if j < n && b[j] == b'"' {
                j += 1;
            }
            p.push(i, j.min(n), s.string);
            i = j.min(n);
            continue;
        }

        // char literal (or Rust lifetime)
        if c == b'\'' {
            let mut j = i + 1;
            let mut ok = false;
            if j < n && b[j] == b'\\' {
                j += 1;
                while j < n && b[j] != b'\'' && b[j] != b'\n' && j < i + 12 {
                    j += 1;
                }
                ok = j < n && b[j] == b'\'';
            } else if j < n && b[j] != b'\n' {
                let len = text[j..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
                j += len;
                ok = j < n && b[j] == b'\'';
            }
            if ok {
                p.push(i, j + 1, s.string);
                i = j + 1;
            } else {
                // lifetime / stray quote
                let mut k = i + 1;
                while k < n && is_ident(b[k]) {
                    k += 1;
                }
                p.push(i, k, if rust { s.ty } else { s.operator });
                i = k;
            }
            continue;
        }

        // number
        if c.is_ascii_digit() || (c == b'.' && i + 1 < n && b[i + 1].is_ascii_digit()) {
            let mut j = i + 1;
            while j < n && (b[j].is_ascii_alphanumeric() || b[j] == b'.' || b[j] == b'_' || b[j] == b'\'') {
                // allow exponent sign: 1e-5
                if (b[j] == b'e' || b[j] == b'E') && j + 1 < n && (b[j + 1] == b'-' || b[j + 1] == b'+') {
                    j += 1;
                }
                j += 1;
            }
            p.push(i, j, s.number);
            i = j;
            continue;
        }

        // identifier / keyword
        if is_ident_start(c) {
            let mut j = i + 1;
            while j < n && is_ident(b[j]) {
                j += 1;
            }
            let word = &text[i..j];
            // look ahead for '(' , '::' or '!'
            let mut k = j;
            while k < n && (b[k] == b' ' || b[k] == b'\t') {
                k += 1;
            }
            let next_paren = k < n && b[k] == b'(';
            let next_scope = j + 1 < n && b[j] == b':' && b[j + 1] == b':';
            let next_bang = rust && j < n && b[j] == b'!' && !(j + 1 < n && b[j + 1] == b'=');

            let color = if control.contains(&word) {
                s.control
            } else if keywords.contains(&word) {
                s.keyword
            } else if types.contains(&word) || next_scope {
                s.ty
            } else if next_paren || next_bang {
                s.function
            } else if word.len() > 1
                && word.bytes().all(|x| x.is_ascii_uppercase() || x.is_ascii_digit() || x == b'_')
            {
                s.macro_
            } else if word.as_bytes()[0].is_ascii_uppercase() && word.bytes().any(|x| x.is_ascii_lowercase()) {
                s.ty
            } else {
                s.ident
            };
            p.push(i, j, color);
            i = j;
            continue;
        }

        // anything else: operator / punctuation (one char, UTF-8 safe)
        let len = text[i..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
        p.push(i, i + len, s.operator);
        i += len;
    }
    p.flush();
    p.job
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{Theme, ThemeKind};

    #[test]
    fn highlight_covers_whole_text() {
        let src = "#include <bits/stdc++.h>\nusing namespace std;\n// hi\nint main(){ cout<<\"ü\"<<'a'<<1.5e-3; /* x */ }\n";
        for kind in [ThemeKind::Light, ThemeKind::Dark] {
            let th = Theme::new(kind);
            let job = layout(src, Lang::Cpp, &th, FontId::monospace(14.0), f32::INFINITY);
            assert_eq!(job.text, src);
        }
        let rs = "fn main<'a>() { let x: &'a str = \"é\"; println!(\"{}\", x); }";
        let job = layout(rs, Lang::Rust, &Theme::new(ThemeKind::Dark), FontId::monospace(14.0), f32::INFINITY);
        assert_eq!(job.text, rs);
    }
}
