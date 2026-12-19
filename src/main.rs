#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod compile;
mod highlight;
mod theme;

use compile::{Diag, LogKind, Msg, Severity};
use eframe::egui::{
    self, text::CCursor, text::CCursorRange, text_edit::TextEditState, Align, Align2, Color32,
    FontId, Id, Key, KeyboardShortcut, Layout, Margin, Modifiers, RichText, Rounding, ScrollArea,
    Sense, Stroke, TextEdit, Ui,
};
use highlight::Lang;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use theme::{Theme, ThemeKind};

const CP1252: [u32; 32] = [
    0x20AC, 0x81, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160, 0x2039,
    0x0152, 0x8D, 0x017D, 0x8F, 0x90, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014,
    0x02DC, 0x2122, 0x0161, 0x203A, 0x0153, 0x9D, 0x017E, 0x0178,
];

const CPP_TEMPLATE: &str = "#ifdef ONLINE_JUDGE\n#include<bits/allocator.h>\n#pragma GCC optimize(\"O3\",\"unroll-loops\",\"Ofast\",\"fast-math\",\"no-stack-protector\")\n#pragma GCC target(\"avx2,bmi,bmi2,lzcnt,popcnt,fma\")\n#endif\n#include<bits/stdc++.h>\nusing namespace std;\n#define IO ios::sync_with_stdio(0);cin.tie(0);cout.tie(0);\n#define ll long long\n#define endl \"\\n\"\n#define vctr vector<ll>\nint main(){\n    IO;\n    ll n;\n    cin>>n;\n    cout<<n+1;\n}\n";
const CPP_HELLO: &str = "#include <iostream>\n\nint main() {\n    std::cout << \"Hello, world!\" << std::endl;\n    return 0;\n}\n";
const RUST_HELLO: &str = "fn main() {\n    println!(\"Hello, world!\");\n}\n";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Enc {
    Utf8,
    Win1252,
}

struct Tab {
    uid: u64,
    path: Option<PathBuf>,
    title: String,
    text: String,
    dirty: bool,
    lang: Lang,
    crlf: bool,
    enc: Enc,
    cache: Option<(u64, egui::text::LayoutJob)>,
    scroll_to: Option<f32>,
    want_focus: bool,
    cursor_line: usize,
    cursor_col: usize,
    cursor_pos: usize,
    cursor_char: usize,
}

#[derive(Default)]
struct Project {
    name: String,
    root: PathBuf,
    sources: Vec<PathBuf>,
    headers: Vec<PathBuf>,
    other: Vec<PathBuf>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LeftTab {
    Projects,
    Symbols,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BottomTab {
    Log,
    Search,
    BuildLog,
    BuildMessages,
}

#[derive(Clone, Copy, PartialEq)]
enum Cmd {
    NewEmpty,
    NewCpp,
    NewCppTemplate,
    NewRust,
    Open,
    OpenFolder,
    Save,
    SaveAs,
    SaveAll,
    CloseTab,
    Quit,
    Build,
    Run,
    BuildRun,
    Rebuild,
    Stop,
    Find,
    ZoomIn,
    ZoomOut,
    ToggleTheme,
}

#[derive(Default)]
struct FindState {
    open: bool,
    needle: String,
    replace: String,
    case: bool,
    status: String,
    focus: bool,
}

struct App {
    theme_kind: ThemeKind,
    theme: Theme,
    font_size: f32,
    tabs: Vec<Tab>,
    active: usize,
    next_uid: u64,
    untitled: u32,
    project: Option<Project>,
    left_tab: LeftTab,
    bottom_tab: BottomTab,
    show_left: bool,
    show_bottom: bool,
    log: Vec<(String, LogKind)>,
    diags: Vec<Diag>,
    search_results: Vec<(usize, String)>,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    slot: compile::ChildSlot,
    busy: bool,
    release: bool,
    std: String,
    extra_flags: String,
    cxx: String,
    cc: String,
    last_workdir: PathBuf,
    last_exe: Option<PathBuf>,
    find: FindState,
    show_settings: bool,
    show_about: bool,
    cmds: Vec<Cmd>,
    pending_close: Option<usize>,
    last_title: String,
}

fn cp1252_char(b: u8) -> char {
    if (0x80..0xA0).contains(&b) {
        char::from_u32(CP1252[(b - 0x80) as usize]).unwrap_or('?')
    } else {
        b as char
    }
}

fn cp1252_byte(c: char) -> u8 {
    let u = c as u32;
    if u < 0x80 || (0xA0..0x100).contains(&u) {
        u as u8
    } else if let Some(p) = CP1252.iter().position(|&t| t == u) {
        0x80 + p as u8
    } else {
        b'?'
    }
}

fn char_to_byte(s: &str, idx: usize) -> usize {
    s.char_indices().nth(idx).map(|(b, _)| b).unwrap_or(s.len())
}

fn hash_of<T: std::hash::Hash>(t: &T) -> u64 {
    use std::hash::Hasher;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    t.hash(&mut h);
    h.finish()
}

fn load_system_font(ctx: &egui::Context) {
    // Use Consolas on Windows (like most editors); otherwise egui's built-in monospace font is used.
    let candidates = [
        "C:\\Windows\\Fonts\\consola.ttf",
        "/System/Library/Fonts/Menlo.ttc",
        "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
    ];
    for p in candidates {
        if let Ok(bytes) = std::fs::read(p) {
            let mut fonts = egui::FontDefinitions::default();
            fonts
                .font_data
                .insert("editor".into(), egui::FontData::from_owned(bytes));
            fonts
                .families
                .entry(egui::FontFamily::Monospace)
                .or_default()
                .insert(0, "editor".into());
            ctx.set_fonts(fonts);
            return;
        }
    }
}

fn is_source(p: &Path) -> bool {
    matches!(
        p.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).as_deref(),
        Some("cpp" | "cc" | "cxx" | "c" | "rs")
    )
}
fn is_header(p: &Path) -> bool {
    matches!(
        p.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).as_deref(),
        Some("h" | "hpp" | "hh" | "hxx")
    )
}

fn scan_dir(dir: &Path, depth: usize, prj: &mut Project) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = rd.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let p = e.path();
        let name = e.file_name().to_string_lossy().to_string();
        if p.is_dir() {
            if depth < 4
                && !name.starts_with('.')
                && !matches!(name.as_str(), "bin" | "obj" | "target" | "build" | "node_modules")
            {
                scan_dir(&p, depth + 1, prj);
            }
        } else if is_source(&p) {
            prj.sources.push(p);
        } else if is_header(&p) {
            prj.headers.push(p);
        } else if matches!(
            p.extension().and_then(|e| e.to_str()),
            Some("txt" | "md" | "cbp" | "toml" | "json")
        ) {
            prj.other.push(p);
        }
    }
}

fn open_project_dir(dir: &Path) -> Project {
    let mut prj = Project {
        name: dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "Project".into()),
        root: dir.to_path_buf(),
        ..Default::default()
    };
    scan_dir(dir, 0, &mut prj);
    prj
}

/// Minimal Code::Blocks .cbp reader: project title and <Unit filename="..."> entries.
fn open_project_cbp(cbp: &Path) -> Option<Project> {
    let text = std::fs::read_to_string(cbp).ok()?;
    let root = cbp.parent()?.to_path_buf();
    let attr = |hay: &str, key: &str| -> Option<String> {
        let i = hay.find(key)? + key.len();
        let j = hay[i..].find('"')?;
        Some(hay[i..i + j].to_string())
    };
    let mut prj = Project {
        name: attr(&text, "<Option title=\"")
            .unwrap_or_else(|| cbp.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()),
        root: root.clone(),
        ..Default::default()
    };
    let mut rest = text.as_str();
    while let Some(i) = rest.find("<Unit filename=\"") {
        rest = &rest[i + 16..];
        if let Some(j) = rest.find('"') {
            let f = rest[..j].replace('\\', "/");
            let p = root.join(&f);
            if is_source(&p) {
                prj.sources.push(p);
            } else if is_header(&p) {
                prj.headers.push(p);
            } else {
                prj.other.push(p);
            }
        }
    }
    Some(prj)
}

fn symbols(text: &str, lang: Lang) -> Vec<(usize, String)> {
    const SKIP: [&str; 8] = ["if", "for", "while", "switch", "return", "else", "do", "case"];
    let mut out = vec![];
    for (i, line) in text.lines().enumerate() {
        match lang {
            Lang::Rust => {
                let t = line.trim_start();
                let t = t.strip_prefix("pub ").unwrap_or(t);
                for kw in ["fn ", "struct ", "enum ", "trait ", "impl "] {
                    if let Some(r) = t.strip_prefix(kw) {
                        let name: String = r.chars().take_while(|c| c.is_alphanumeric() || *c == '_' || *c == '<' || *c == '>').collect();
                        if !name.is_empty() {
                            out.push((i + 1, format!("{}{}", kw, name)));
                        }
                        break;
                    }
                }
            }
            Lang::Cpp | Lang::C => {
                let first = line.chars().next().unwrap_or(' ');
                if !(first.is_alphabetic() || first == '_') || line.trim_end().ends_with(';') {
                    continue;
                }
                for kw in ["struct ", "class ", "enum ", "namespace "] {
                    if line.starts_with(kw) {
                        let name: String = line[kw.len()..].chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
                        out.push((i + 1, format!("{kw}{name}")));
                    }
                }
                if let Some(p) = line.find('(') {
                    let prefix = &line[..p];
                    if prefix.contains('=') {
                        continue;
                    }
                    let toks: Vec<&str> = prefix.split_whitespace().collect();
                    if toks.len() >= 2 && !SKIP.contains(&toks[0]) {
                        let name = toks[toks.len() - 1].trim_start_matches(['*', '&']);
                        if !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_' || c == ':' || c == '~') {
                            out.push((i + 1, format!("{name}()")));
                        }
                    }
                }
            }
            Lang::Plain => {}
        }
    }
    out
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        load_system_font(&cc.egui_ctx);
        let get = |k: &str| cc.storage.and_then(|s| s.get_string(k));
        let theme_kind = get("theme").map(|s| ThemeKind::from_str(&s)).unwrap_or(ThemeKind::Dark);
        let theme = Theme::new(theme_kind);
        theme.apply(&cc.egui_ctx);
        let (tx, rx) = channel();
        let mut app = App {
            theme_kind,
            theme,
            font_size: get("font").and_then(|s| s.parse().ok()).unwrap_or(15.0),
            tabs: vec![],
            active: 0,
            next_uid: 1,
            untitled: 0,
            project: None,
            left_tab: LeftTab::Projects,
            bottom_tab: BottomTab::BuildLog,
            show_left: true,
            show_bottom: true,
            log: vec![],
            diags: vec![],
            search_results: vec![],
            tx,
            rx,
            slot: Arc::new(Mutex::new(None)),
            busy: false,
            release: get("release").as_deref() == Some("1"),
            std: get("std").unwrap_or_else(|| "c++17".into()),
            extra_flags: get("extra").unwrap_or_default(),
            cxx: get("cxx").unwrap_or_else(|| "g++".into()),
            cc: get("cc").unwrap_or_else(|| "gcc".into()),
            last_workdir: PathBuf::new(),
            last_exe: None,
            find: FindState::default(),
            show_settings: false,
            show_about: false,
            cmds: vec![],
            pending_close: None,
            last_title: String::new(),
        };
        if let Some(p) = get("project").filter(|s| !s.is_empty()) {
            app.open_path(Path::new(&p));
        }
        if let Some(files) = get("files") {
            for f in files.lines().filter(|l| !l.is_empty()) {
                app.open_path(Path::new(f));
            }
        }
        for a in std::env::args().skip(1) {
            match a.as_str() {
                "--light" | "--dark" => {
                    app.theme_kind = if a == "--light" { ThemeKind::Light } else { ThemeKind::Dark };
                    app.theme = Theme::new(app.theme_kind);
                    app.theme.apply(&cc.egui_ctx);
                }
                _ => app.open_path(Path::new(&a)),
            }
        }
        app
    }

    // ---------- files ----------

    fn push_tab(&mut self, path: Option<PathBuf>, text: String, crlf: bool, enc: Enc, title: Option<String>) {
        let uid = self.next_uid;
        self.next_uid += 1;
        let title = title.unwrap_or_else(|| {
            path.as_ref()
                .and_then(|p| p.file_name())
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "Untitled".into())
        });
        let lang = Lang::of(path.as_deref().or(Some(Path::new(&title))));
        self.tabs.push(Tab {
            uid,
            path,
            title,
            text,
            dirty: false,
            lang,
            crlf,
            enc,
            cache: None,
            scroll_to: None,
            want_focus: true,
            cursor_line: 1,
            cursor_col: 1,
            cursor_pos: 0,
            cursor_char: 0,
        });
        self.active = self.tabs.len() - 1;
    }

    fn new_file(&mut self, name: &str, text: &str) {
        self.untitled += 1;
        let (stem, ext) = name.rsplit_once('.').unwrap_or((name, ""));
        let title = if self.untitled == 1 {
            name.to_string()
        } else {
            format!("{stem}{}.{ext}", self.untitled)
        };
        self.push_tab(None, text.to_string(), cfg!(windows), Enc::Utf8, Some(title));
        self.tabs[self.active].dirty = true;
    }

    fn open_path(&mut self, path: &Path) {
        if path.is_dir() {
            self.project = Some(open_project_dir(path));
            return;
        }
        if path.extension().map_or(false, |e| e.eq_ignore_ascii_case("cbp")) {
            if let Some(p) = open_project_cbp(path) {
                let first = p.sources.first().cloned();
                self.project = Some(p);
                if let Some(f) = first {
                    self.open_path(&f);
                }
            }
            return;
        }
        if let Some(i) = self.tabs.iter().position(|t| t.path.as_deref() == Some(path)) {
            self.active = i;
            self.tabs[i].want_focus = true;
            return;
        }
        match std::fs::read(path) {
            Ok(bytes) => {
                let (text, enc) = match String::from_utf8(bytes) {
                    Ok(s) => (s, Enc::Utf8),
                    Err(e) => (e.into_bytes().iter().map(|&b| cp1252_char(b)).collect(), Enc::Win1252),
                };
                let text = text.trim_start_matches('\u{feff}').to_string();
                let crlf = text.contains("\r\n");
                let text = text.replace("\r\n", "\n").replace('\t', "    ");
                self.push_tab(Some(path.to_path_buf()), text, crlf, enc, None);
            }
            Err(e) => self.log_push(format!("Cannot open {}: {e}", path.display()), LogKind::Error),
        }
    }

    fn save_tab(&mut self, idx: usize, force_dialog: bool) -> bool {
        if idx >= self.tabs.len() {
            return false;
        }
        let path = if force_dialog || self.tabs[idx].path.is_none() {
            let mut d = rfd::FileDialog::new().set_file_name(&self.tabs[idx].title);
            if let Some(p) = &self.project {
                d = d.set_directory(&p.root);
            }
            match d.save_file() {
                Some(p) => p,
                None => return false,
            }
        } else {
            self.tabs[idx].path.clone().unwrap()
        };
        let t = &self.tabs[idx];
        let mut s = t.text.clone();
        if t.crlf {
            s = s.replace('\n', "\r\n");
        }
        let bytes: Vec<u8> = match t.enc {
            Enc::Utf8 => s.into_bytes(),
            Enc::Win1252 => s.chars().map(cp1252_byte).collect(),
        };
        match std::fs::write(&path, bytes) {
            Ok(()) => {
                let t = &mut self.tabs[idx];
                t.title = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                t.lang = Lang::of(Some(&path));
                t.cache = None;
                t.path = Some(path.clone());
                t.dirty = false;
                if let Some(p) = &mut self.project {
                    if path.starts_with(&p.root) && !p.sources.contains(&path) && is_source(&path) {
                        p.sources.push(path);
                    }
                }
                true
            }
            Err(e) => {
                self.log_push(format!("Cannot save: {e}"), LogKind::Error);
                false
            }
        }
    }

    fn close_tab(&mut self, idx: usize) {
        if idx < self.tabs.len() {
            self.tabs.remove(idx);
            if self.active >= self.tabs.len() && self.active > 0 {
                self.active -= 1;
            }
        }
    }

    fn log_push(&mut self, s: String, k: LogKind) {
        self.log.push((s, k));
    }

    // ---------- build / run ----------

    fn build(&mut self, run_after: bool) {
        if self.busy {
            return;
        }
        for i in 0..self.tabs.len() {
            if self.tabs[i].dirty && self.tabs[i].path.is_some() {
                self.save_tab(i, false);
            }
        }
        let active_path = self.tabs.get(self.active).and_then(|t| t.path.clone());
        if active_path.is_none() {
            if self.tabs.get(self.active).map_or(true, |t| t.lang == Lang::Plain) {
                self.log_push("Nothing to build: open a C/C++ or Rust file first.".into(), LogKind::Error);
                self.bottom_tab = BottomTab::BuildLog;
                return;
            }
            if !self.save_tab(self.active, true) {
                return;
            }
        }
        let active_path = self.tabs[self.active].path.clone().unwrap();
        let (sources, workdir, name) = match &self.project {
            Some(p)
                if active_path.starts_with(&p.root)
                    && Lang::of(Some(&active_path)) != Lang::Rust
                    && !p.sources.is_empty() =>
            {
                let src: Vec<PathBuf> = p.sources.iter().filter(|s| Lang::of(Some(s)) != Lang::Rust).cloned().collect();
                (src, p.root.clone(), p.name.clone())
            }
            _ => (
                vec![active_path.clone()],
                active_path.parent().map(|p| p.to_path_buf()).unwrap_or_default(),
                active_path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "out".into()),
            ),
        };
        let name: String = name.chars().map(|c| if c.is_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect();
        let req = compile::BuildRequest {
            sources,
            workdir: workdir.clone(),
            name,
            release: self.release,
            std: self.std.clone(),
            extra_flags: self.extra_flags.clone(),
            cxx: self.cxx.clone(),
            cc: self.cc.clone(),
            run_after,
        };
        self.last_workdir = workdir;
        self.last_exe = Some(compile::output_path(&req));
        self.log.clear();
        self.diags.clear();
        self.bottom_tab = BottomTab::BuildLog;
        self.show_bottom = true;
        self.busy = true;
        compile::start_build(req, self.tx.clone(), self.slot.clone());
    }

    fn run_only(&mut self) {
        if self.busy {
            return;
        }
        match self.last_exe.clone().filter(|e| e.exists()) {
            Some(exe) => {
                self.busy = true;
                self.bottom_tab = BottomTab::BuildLog;
                compile::run_exe(&exe, &self.last_workdir.clone(), self.tx.clone(), self.slot.clone());
            }
            None => self.build(true),
        }
    }

    fn stop(&mut self) {
        if let Some(mut c) = self.slot.lock().unwrap().take() {
            let _ = c.kill();
        }
    }

    fn poll_messages(&mut self) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Log(s, k) => self.log.push((s, k)),
                Msg::Diag(d) => self.diags.push(d),
                Msg::BuildDone { exe, run_after } => {
                    self.busy = false;
                    let errs = self.diags.iter().filter(|d| d.severity == Severity::Error).count();
                    let warns = self.diags.iter().filter(|d| d.severity == Severity::Warning).count();
                    self.log.push((format!("-------------- Build: {} ({} error(s), {} warning(s)) --------------", if exe.is_some() { "OK" } else { "FAILED" }, errs, warns), LogKind::Info));
                    if exe.is_none() && !self.diags.is_empty() {
                        self.bottom_tab = BottomTab::BuildMessages;
                    }
                    if let (Some(exe), true) = (exe, run_after) {
                        self.busy = true;
                        compile::run_exe(&exe, &self.last_workdir.clone(), self.tx.clone(), self.slot.clone());
                    }
                }
                Msg::RunDone => self.busy = false,
            }
        }
    }

    // ---------- editor helpers ----------

    fn select_range(&mut self, ctx: &egui::Context, a: usize, b: usize) {
        let idx = self.active;
        let Some(tab) = self.tabs.get_mut(idx) else { return };
        let id = Id::new(("editor", tab.uid));
        let mut st = TextEditState::load(ctx, id).unwrap_or_default();
        st.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(a), CCursor::new(b))));
        st.store(ctx, id);
        let byte = char_to_byte(&tab.text, a);
        let row = tab.text[..byte].matches('\n').count();
        let row_h = ctx.fonts(|f| f.row_height(&FontId::monospace(self.font_size)));
        tab.scroll_to = Some((row as f32 * row_h - 150.0).max(0.0));
        tab.want_focus = true;
    }

    fn goto_line(&mut self, ctx: &egui::Context, line: usize, col: usize) {
        let Some(tab) = self.tabs.get(self.active) else { return };
        let mut idx = 0usize;
        for (i, l) in tab.text.split('\n').enumerate() {
            if i + 1 == line {
                idx += col.saturating_sub(1).min(l.chars().count());
                break;
            }
            idx += l.chars().count() + 1;
        }
        self.select_range(ctx, idx, idx);
    }

    fn open_and_goto(&mut self, ctx: &egui::Context, file: &str, line: usize, col: usize) {
        let mut p = PathBuf::from(file);
        if p.is_relative() {
            p = self.last_workdir.join(p);
        }
        self.open_path(&p);
        self.goto_line(ctx, line, col);
    }

    fn find_next(&mut self, ctx: &egui::Context, backwards: bool) {
        let Some(tab) = self.tabs.get(self.active) else { return };
        if self.find.needle.is_empty() {
            return;
        }
        let (hay, needle) = if self.find.case {
            (tab.text.clone(), self.find.needle.clone())
        } else {
            (tab.text.to_lowercase(), self.find.needle.to_lowercase())
        };
        if hay.len() != tab.text.len() {
            self.find.status = "Unsupported characters for case-insensitive search".into();
            return;
        }
        let cur = char_to_byte(&tab.text, tab.cursor_char);
        let found = if backwards {
            hay[..cur.saturating_sub(0)].rfind(&needle).or_else(|| hay.rfind(&needle))
        } else {
            hay[cur..].find(&needle).map(|p| p + cur).or_else(|| hay.find(&needle))
        };
        match found {
            Some(b) => {
                let a = tab.text[..b].chars().count();
                let e = a + needle.chars().count();
                self.find.status.clear();
                self.select_range(ctx, a, e);
            }
            None => self.find.status = "Not found".into(),
        }
    }

    fn replace_one(&mut self, ctx: &egui::Context) {
        let idx = self.active;
        let Some(tab) = self.tabs.get_mut(idx) else { return };
        let sel = TextEditState::load(ctx, Id::new(("editor", tab.uid)))
            .and_then(|s| s.cursor.char_range())
            .map(|r| (r.primary.index.min(r.secondary.index), r.primary.index.max(r.secondary.index)));
        if let Some((a, b)) = sel {
            if a != b {
                let (ba, bb) = (char_to_byte(&tab.text, a), char_to_byte(&tab.text, b));
                let selected = tab.text[ba..bb].to_string();
                let same = if self.find.case { selected == self.find.needle } else { selected.to_lowercase() == self.find.needle.to_lowercase() };
                if same {
                    tab.text.replace_range(ba..bb, &self.find.replace);
                    tab.dirty = true;
                    tab.cursor_char = a + self.find.replace.chars().count();
                }
            }
        }
        self.find_next(ctx, false);
    }

    fn replace_all(&mut self) {
        let Some(tab) = self.tabs.get_mut(self.active) else { return };
        if self.find.needle.is_empty() {
            return;
        }
        let n = tab.text.matches(&self.find.needle).count();
        tab.text = tab.text.replace(&self.find.needle, &self.find.replace);
        tab.dirty = tab.dirty || n > 0;
        self.find.status = format!("Replaced {n} occurrence(s)");
    }

    fn find_all(&mut self) {
        self.search_results.clear();
        let Some(tab) = self.tabs.get(self.active) else { return };
        if self.find.needle.is_empty() {
            return;
        }
        let nd = if self.find.case { self.find.needle.clone() } else { self.find.needle.to_lowercase() };
        for (i, l) in tab.text.lines().enumerate() {
            let hit = if self.find.case { l.contains(&nd) } else { l.to_lowercase().contains(&nd) };
            if hit {
                self.search_results.push((i + 1, l.trim().to_string()));
            }
        }
        self.bottom_tab = BottomTab::Search;
        self.show_bottom = true;
    }

    // ---------- commands ----------

    fn run_cmds(&mut self, ctx: &egui::Context) {
        let cmds = std::mem::take(&mut self.cmds);
        for c in cmds {
            match c {
                Cmd::NewEmpty => self.new_file("Untitled.txt", ""),
                Cmd::NewCpp => self.new_file("main.cpp", CPP_HELLO),
                Cmd::NewCppTemplate => self.new_file("main.cpp", CPP_TEMPLATE),
                Cmd::NewRust => self.new_file("main.rs", RUST_HELLO),
                Cmd::Open => {
                    if let Some(files) = rfd::FileDialog::new().pick_files() {
                        for f in files {
                            self.open_path(&f);
                        }
                    }
                }
                Cmd::OpenFolder => {
                    if let Some(d) = rfd::FileDialog::new().pick_folder() {
                        self.open_path(&d);
                    }
                }
                Cmd::Save => {
                    self.save_tab(self.active, false);
                }
                Cmd::SaveAs => {
                    self.save_tab(self.active, true);
                }
                Cmd::SaveAll => {
                    for i in 0..self.tabs.len() {
                        if self.tabs[i].dirty {
                            self.save_tab(i, false);
                        }
                    }
                }
                Cmd::CloseTab => {
                    if self.active < self.tabs.len() {
                        if self.tabs[self.active].dirty {
                            self.pending_close = Some(self.active);
                        } else {
                            self.close_tab(self.active);
                        }
                    }
                }
                Cmd::Quit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                Cmd::Build => self.build(false),
                Cmd::Run => self.run_only(),
                Cmd::BuildRun => self.build(true),
                Cmd::Rebuild => {
                    if let Some(e) = &self.last_exe {
                        let _ = std::fs::remove_file(e);
                    }
                    self.build(false);
                }
                Cmd::Stop => self.stop(),
                Cmd::Find => {
                    self.find.open = true;
                    self.find.focus = true;
                }
                Cmd::ZoomIn => self.font_size = (self.font_size + 1.0).min(40.0),
                Cmd::ZoomOut => self.font_size = (self.font_size - 1.0).max(8.0),
                Cmd::ToggleTheme => {
                    self.theme_kind = if self.theme_kind == ThemeKind::Dark { ThemeKind::Light } else { ThemeKind::Dark };
                    self.theme = Theme::new(self.theme_kind);
                    self.theme.apply(ctx);
                }
            }
        }
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        let table: [(Modifiers, Key, Cmd); 14] = [
            (Modifiers::COMMAND | Modifiers::SHIFT, Key::S, Cmd::SaveAll),
            (Modifiers::COMMAND | Modifiers::SHIFT, Key::O, Cmd::OpenFolder),
            (Modifiers::COMMAND, Key::S, Cmd::Save),
            (Modifiers::COMMAND, Key::O, Cmd::Open),
            (Modifiers::COMMAND, Key::N, Cmd::NewCpp),
            (Modifiers::COMMAND, Key::W, Cmd::CloseTab),
            (Modifiers::COMMAND, Key::F, Cmd::Find),
            (Modifiers::COMMAND, Key::Equals, Cmd::ZoomIn),
            (Modifiers::COMMAND, Key::Minus, Cmd::ZoomOut),
            (Modifiers::COMMAND, Key::F9, Cmd::Build),
            (Modifiers::COMMAND, Key::F10, Cmd::Run),
            (Modifiers::NONE, Key::F9, Cmd::BuildRun),
            (Modifiers::COMMAND | Modifiers::SHIFT, Key::F9, Cmd::Rebuild),
            (Modifiers::COMMAND, Key::F2, Cmd::Stop),
        ];
        for (m, k, c) in table {
            if ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(m, k))) {
                self.cmds.push(c);
            }
        }
    }
}

// ---------- UI pieces ----------

fn tool_button(ui: &mut Ui, label: &str, tip: &str) -> bool {
    ui.add(egui::Button::new(RichText::new(label).size(15.0)).min_size(egui::vec2(26.0, 22.0)))
        .on_hover_text(tip)
        .clicked()
}

impl App {
    fn menu_bar(&mut self, ui: &mut Ui) {
        let cmds = &mut self.cmds;
        egui::menu::bar(ui, |ui| {
            ui.menu_button("File", |ui| {
                ui.menu_button("New", |ui| {
                    if ui.button("C/C++ source  (Ctrl+N)").clicked() { cmds.push(Cmd::NewCpp); ui.close_menu(); }
                    if ui.button("C++ competitive template").clicked() { cmds.push(Cmd::NewCppTemplate); ui.close_menu(); }
                    if ui.button("Rust source").clicked() { cmds.push(Cmd::NewRust); ui.close_menu(); }
                    if ui.button("Empty file").clicked() { cmds.push(Cmd::NewEmpty); ui.close_menu(); }
                });
                if ui.button("Open...  (Ctrl+O)").clicked() { cmds.push(Cmd::Open); ui.close_menu(); }
                if ui.button("Open folder as project...  (Ctrl+Shift+O)").clicked() { cmds.push(Cmd::OpenFolder); ui.close_menu(); }
                ui.separator();
                if ui.button("Save  (Ctrl+S)").clicked() { cmds.push(Cmd::Save); ui.close_menu(); }
                if ui.button("Save as...").clicked() { cmds.push(Cmd::SaveAs); ui.close_menu(); }
                if ui.button("Save all  (Ctrl+Shift+S)").clicked() { cmds.push(Cmd::SaveAll); ui.close_menu(); }
                ui.separator();
                if ui.button("Close  (Ctrl+W)").clicked() { cmds.push(Cmd::CloseTab); ui.close_menu(); }
                if ui.button("Quit").clicked() { cmds.push(Cmd::Quit); ui.close_menu(); }
            });
            ui.menu_button("Edit", |ui| {
                ui.label(RichText::new("Undo / Redo / Cut / Copy / Paste:\nCtrl+Z / Ctrl+Y / Ctrl+X / Ctrl+C / Ctrl+V").weak());
            });
            ui.menu_button("View", |ui| {
                ui.menu_button("Theme", |ui| {
                    let mut k = self.theme_kind;
                    if ui.radio_value(&mut k, ThemeKind::Light, "Light").clicked() || ui.radio_value(&mut k, ThemeKind::Dark, "Dark (VS Code)").clicked() {
                        if k != self.theme_kind { cmds.push(Cmd::ToggleTheme); }
                        ui.close_menu();
                    }
                });
                ui.checkbox(&mut self.show_left, "Management panel");
                ui.checkbox(&mut self.show_bottom, "Logs & others");
                ui.separator();
                if ui.button("Zoom in  (Ctrl +)").clicked() { cmds.push(Cmd::ZoomIn); }
                if ui.button("Zoom out  (Ctrl -)").clicked() { cmds.push(Cmd::ZoomOut); }
            });
            ui.menu_button("Search", |ui| {
                if ui.button("Find / Replace...  (Ctrl+F)").clicked() { cmds.push(Cmd::Find); ui.close_menu(); }
            });
            ui.menu_button("Build", |ui| {
                if ui.button("Build  (Ctrl+F9)").clicked() { cmds.push(Cmd::Build); ui.close_menu(); }
                if ui.button("Run  (Ctrl+F10)").clicked() { cmds.push(Cmd::Run); ui.close_menu(); }
                if ui.button("Build and run  (F9)").clicked() { cmds.push(Cmd::BuildRun); ui.close_menu(); }
                if ui.button("Rebuild  (Ctrl+Shift+F9)").clicked() { cmds.push(Cmd::Rebuild); ui.close_menu(); }
                if ui.button("Stop build  (Ctrl+F2)").clicked() { cmds.push(Cmd::Stop); ui.close_menu(); }
            });
            ui.menu_button("Settings", |ui| {
                if ui.button("Compiler and editor...").clicked() { self.show_settings = true; ui.close_menu(); }
            });
            ui.menu_button("Help", |ui| {
                if ui.button("About").clicked() { self.show_about = true; ui.close_menu(); }
            });
        });
    }

    fn toolbar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let c = &mut self.cmds;
            if tool_button(ui, "📄", "New (Ctrl+N)") { c.push(Cmd::NewCpp); }
            if tool_button(ui, "📂", "Open (Ctrl+O)") { c.push(Cmd::Open); }
            if tool_button(ui, "💾", "Save (Ctrl+S)") { c.push(Cmd::Save); }
            if tool_button(ui, "🗐", "Save all (Ctrl+Shift+S)") { c.push(Cmd::SaveAll); }
            ui.separator();
            if tool_button(ui, "🔍", "Find / Replace (Ctrl+F)") { c.push(Cmd::Find); }
            ui.separator();
            let idle = !self.busy;
            ui.add_enabled_ui(idle, |ui| {
                if tool_button(ui, "⚙", "Build (Ctrl+F9)") { c.push(Cmd::Build); }
                if tool_button(ui, "▶", "Run (Ctrl+F10)") { c.push(Cmd::Run); }
                if tool_button(ui, "⚙▶", "Build and run (F9)") { c.push(Cmd::BuildRun); }
                if tool_button(ui, "🔄", "Rebuild (Ctrl+Shift+F9)") { c.push(Cmd::Rebuild); }
            });
            if tool_button(ui, "⏹", "Stop (Ctrl+F2)") { c.push(Cmd::Stop); }
            egui::ComboBox::from_id_salt("target")
                .width(80.0)
                .selected_text(if self.release { "Release" } else { "Debug" })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.release, false, "Debug");
                    ui.selectable_value(&mut self.release, true, "Release");
                });
            if self.busy {
                ui.spinner();
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let (icon, tip) = if self.theme.is_dark() { ("☀", "Switch to Light mode") } else { ("🌙", "Switch to Dark mode (VS Code)") };
                if tool_button(ui, icon, tip) { c.push(Cmd::ToggleTheme); }
                if tool_button(ui, "🔎−", "Zoom out") { c.push(Cmd::ZoomOut); }
                if tool_button(ui, "🔎+", "Zoom in") { c.push(Cmd::ZoomIn); }
            });
        });
    }

    fn left_panel(&mut self, ui: &mut Ui) {
        let th = self.theme;
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.left_tab, LeftTab::Projects, "Projects");
            ui.selectable_value(&mut self.left_tab, LeftTab::Symbols, "Symbols");
        });
        ui.separator();
        let mut open: Option<PathBuf> = None;
        let mut jump: Option<usize> = None;
        let active_path = self.tabs.get(self.active).and_then(|t| t.path.clone());
        ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| match self.left_tab {
            LeftTab::Projects => {
                egui::CollapsingHeader::new("Workspace").default_open(true).show(ui, |ui| {
                    if let Some(p) = &self.project {
                        egui::CollapsingHeader::new(RichText::new(&p.name).strong())
                            .id_salt("prj")
                            .default_open(true)
                            .show(ui, |ui| {
                                for (label, files) in [("Sources", &p.sources), ("Headers", &p.headers), ("Other", &p.other)] {
                                    if files.is_empty() {
                                        continue;
                                    }
                                    egui::CollapsingHeader::new(label).id_salt(label).default_open(label == "Sources").show(ui, |ui| {
                                        for f in files {
                                            let name = f.strip_prefix(&p.root).unwrap_or(f).to_string_lossy().to_string();
                                            let sel = active_path.as_deref() == Some(f.as_path());
                                            if ui.selectable_label(sel, name).clicked() {
                                                open = Some(f.clone());
                                            }
                                        }
                                    });
                                }
                            });
                    } else {
                        ui.label(RichText::new("No project. Use File > Open folder as project...").weak());
                        for (i, t) in self.tabs.iter().enumerate() {
                            if let Some(p) = &t.path {
                                if ui.selectable_label(i == self.active, &t.title).clicked() {
                                    open = Some(p.clone());
                                }
                            }
                        }
                    }
                });
            }
            LeftTab::Symbols => {
                if let Some(t) = self.tabs.get(self.active) {
                    for (line, name) in symbols(&t.text, t.lang) {
                        if ui.selectable_label(false, RichText::new(format!("{name}  :{line}")).color(th.syntax.function)).clicked() {
                            jump = Some(line);
                        }
                    }
                }
            }
        });
        if let Some(p) = open {
            self.open_path(&p);
        }
        if let Some(l) = jump {
            let ctx = ui.ctx().clone();
            self.goto_line(&ctx, l, 1);
        }
    }

    fn tab_bar(&mut self, ui: &mut Ui) {
        let th = self.theme;
        let mut activate = None;
        let mut close = None;
        egui::Frame::none().fill(th.tab_inactive_bg).show(ui, |ui| {
            ScrollArea::horizontal().id_salt("tabs").show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 1.0;
                    for (i, t) in self.tabs.iter().enumerate() {
                        let active = i == self.active;
                        let (bg, fg) = if active { (th.tab_active_bg, th.tab_active_fg) } else { (th.tab_inactive_bg, th.tab_inactive_fg) };
                        let label = if t.dirty { format!("{} *", t.title) } else { t.title.clone() };
                        let r = egui::Frame::none().fill(bg).inner_margin(Margin::symmetric(10.0, 5.0)).show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let l = ui.add(egui::Label::new(RichText::new(label).color(fg)).selectable(false).sense(Sense::click()));
                                let x = ui.add(egui::Button::new(RichText::new("×").size(15.0).color(fg)).frame(false));
                                (l, x)
                            }).inner
                        });
                        let (l, x) = r.inner;
                        if active {
                            let rect = r.response.rect;
                            ui.painter().hline(rect.x_range(), rect.top(), Stroke::new(2.0_f32, th.accent));
                        }
                        if l.clicked() { activate = Some(i); }
                        if l.middle_clicked() || x.clicked() { close = Some(i); }
                    }
                });
            });
        });
        if let Some(i) = activate {
            self.active = i;
            self.tabs[i].want_focus = true;
        }
        if let Some(i) = close {
            if self.tabs[i].dirty {
                self.pending_close = Some(i);
            } else {
                self.close_tab(i);
            }
        }
    }

    fn editor(&mut self, ui: &mut Ui) {
        let th = self.theme;
        let fs = self.font_size;
        let font = FontId::monospace(fs);
        let row_h = ui.fonts(|f| f.row_height(&font));
        let char_w = ui.fonts(|f| f.glyph_width(&font, '0'));
        let idx = self.active;
        let tab = &mut self.tabs[idx];
        let lines = tab.text.matches('\n').count() + 1;
        let digits = lines.to_string().len().max(3);
        let gutter_w = char_w * digits as f32 + 28.0;
        let avail = ui.available_rect_before_wrap();
        let id = Id::new(("editor", tab.uid));

        handle_keys(ui, id, tab);

        let mut sa = ScrollArea::both().id_salt(("sa", tab.uid)).auto_shrink([false, false]);
        if let Some(y) = tab.scroll_to.take() {
            sa = sa.vertical_scroll_offset(y);
        }
        let key = hash_of(&(&tab.text, fs.to_bits(), th.kind as u8, tab.lang as u8));
        let lang = tab.lang;
        let rows = ((avail.height() / row_h) as usize).max(1);
        let Tab { text, cache, .. } = tab;
        let out = sa.show(ui, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
            ui.horizontal_top(|ui| {
                ui.add_space(gutter_w);
                let hl_slot = ui.painter().add(egui::Shape::Noop);
                let mut layouter = |_ui: &Ui, s: &str, _wrap: f32| {
                    if cache.as_ref().map(|c| c.0) != Some(key) {
                        *cache = Some((key, highlight::layout(s, lang, &th, font.clone(), f32::INFINITY)));
                    }
                    _ui.fonts(|f| f.layout_job(cache.as_ref().unwrap().1.clone()))
                };
                let te = TextEdit::multiline(text)
                    .id(id)
                    .font(font.clone())
                    .frame(false)
                    .margin(Margin::symmetric(8.0, 0.0))
                    .text_color(th.editor_fg)
                    .desired_width(avail.width() - gutter_w)
                    .desired_rows(rows)
                    .lock_focus(true)
                    .layouter(&mut layouter)
                    .show(ui);
                if let Some(r) = te.cursor_range {
                    let y = te.galley_pos.y + r.primary.rcursor.row as f32 * row_h;
                    let right = ui.clip_rect().right().max(te.response.rect.right());
                    let rect = egui::Rect::from_min_max(egui::pos2(te.response.rect.left() - 8.0, y), egui::pos2(right, y + row_h));
                    ui.painter().set(hl_slot, egui::Shape::rect_filled(rect, 0.0, th.current_line));
                }
                te
            })
            .inner
        });

        let te = out.inner;
        if te.response.changed() {
            tab.dirty = true;
        }
        if tab.want_focus {
            ui.memory_mut(|m| m.request_focus(id));
            tab.want_focus = false;
        }
        let mut cur_row = None;
        if let Some(r) = te.cursor_range {
            let rc = r.primary.rcursor;
            tab.cursor_line = rc.row + 1;
            tab.cursor_col = rc.column + 1;
            tab.cursor_pos = r.primary.ccursor.index;
            tab.cursor_char = r.primary.ccursor.index;
            cur_row = Some(rc.row);
        }

        // fixed line-number gutter + current-line highlight drawn over the scroll area
        let inner = out.inner_rect;
        let off = out.state.offset;
        let painter = ui.painter_at(inner);
        let g = egui::Rect::from_min_size(inner.min, egui::vec2(gutter_w, inner.height()));
        painter.rect_filled(g, 0.0, th.gutter_bg);
        painter.vline(g.right(), g.y_range(), Stroke::new(1.0_f32, th.border));
        let first = (off.y / row_h).floor().max(0.0) as usize;
        let last = (((off.y + inner.height()) / row_h).ceil() as usize + 1).min(lines);
        for ln in first..last {
            let y = inner.top() + ln as f32 * row_h - off.y;
            let color = if Some(ln) == cur_row { th.gutter_fg_active } else { th.gutter_fg };
            painter.text(egui::pos2(g.right() - 12.0, y), Align2::RIGHT_TOP, ln + 1, font.clone(), color);
        }
    }

    fn bottom_panel(&mut self, ui: &mut Ui) {
        let th = self.theme;
        ui.horizontal(|ui| {
            ui.label(RichText::new("Logs & others").strong());
            ui.separator();
            ui.selectable_value(&mut self.bottom_tab, BottomTab::Log, "RustBlocks");
            ui.selectable_value(&mut self.bottom_tab, BottomTab::Search, "Search results");
            ui.selectable_value(&mut self.bottom_tab, BottomTab::BuildLog, "Build log");
            let n = self.diags.iter().filter(|d| d.severity != Severity::Note).count();
            ui.selectable_value(&mut self.bottom_tab, BottomTab::BuildMessages, format!("Build messages ({n})"));
        });
        ui.separator();
        let mut jump: Option<(String, usize, usize)> = None;
        let mut jump_line: Option<usize> = None;
        let row_h = ui.text_style_height(&egui::TextStyle::Monospace) + 2.0;
        match self.bottom_tab {
            BottomTab::Log => {
                ui.label(RichText::new("RustBlocks — a lightweight Code::Blocks-style IDE written in Rust.").monospace());
            }
            BottomTab::BuildLog => {
                ScrollArea::both().auto_shrink([false, false]).stick_to_bottom(true).show_rows(ui, row_h, self.log.len(), |ui, range| {
                    for (s, k) in &self.log[range] {
                        let mut t = RichText::new(s).monospace();
                        t = match k {
                            LogKind::Normal => t,
                            LogKind::Info => t.color(th.info).italics(),
                            LogKind::Error => t.color(th.error),
                            LogKind::Warning => t.color(th.warning),
                        };
                        ui.add(egui::Label::new(t).extend());
                    }
                });
            }
            BottomTab::BuildMessages => {
                ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
                    for d in &self.diags {
                        let c = match d.severity {
                            Severity::Error => th.error,
                            Severity::Warning => th.warning,
                            Severity::Note => th.info,
                        };
                        let name = Path::new(&d.file).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                        let txt = RichText::new(format!("{}:{}:{}  {}", name, d.line, d.col, d.text)).monospace().color(c);
                        if ui.add(egui::Label::new(txt).sense(Sense::click()).extend()).clicked() {
                            jump = Some((d.file.clone(), d.line, d.col));
                        }
                    }
                });
            }
            BottomTab::Search => {
                ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
                    for (line, text) in &self.search_results {
                        if ui.add(egui::Label::new(RichText::new(format!("{line}: {text}")).monospace()).sense(Sense::click()).extend()).clicked() {
                            jump_line = Some(*line);
                        }
                    }
                });
            }
        }
        let ctx = ui.ctx().clone();
        if let Some((f, l, c)) = jump {
            self.open_and_goto(&ctx, &f, l, c);
        }
        if let Some(l) = jump_line {
            self.goto_line(&ctx, l, 1);
        }
    }

    fn status_bar(&mut self, ui: &mut Ui) {
        let th = self.theme;
        let fg = th.status_fg;
        let t = self.tabs.get(self.active);
        ui.horizontal(|ui| {
            let sep = |ui: &mut Ui| {
                ui.separator();
            };
            let s = |ui: &mut Ui, text: String| {
                ui.label(RichText::new(text).color(fg).size(12.5));
            };
            match t {
                Some(t) => {
                    s(ui, t.path.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| t.title.clone()));
                    sep(ui);
                    s(ui, t.lang.label().into());
                    sep(ui);
                    s(ui, if t.crlf { "Windows (CR+LF)".into() } else { "Unix (LF)".into() });
                    sep(ui);
                    s(ui, if t.enc == Enc::Utf8 { "UTF-8".into() } else { "WINDOWS-1252".into() });
                    sep(ui);
                    s(ui, format!("Line {}, Col {}, Pos {}", t.cursor_line, t.cursor_col, t.cursor_pos));
                    sep(ui);
                    s(ui, "Insert".into());
                    sep(ui);
                    s(ui, "Read/Write".into());
                    sep(ui);
                    s(ui, if self.busy { "Working…".into() } else { "default".into() });
                }
                None => s(ui, "Ready".into()),
            }
        });
    }

    fn welcome(&mut self, ui: &mut Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() * 0.3);
            ui.label(RichText::new("RustBlocks").size(34.0).strong());
            ui.label(RichText::new("A lightweight Code::Blocks-style IDE written in Rust").weak());
            ui.add_space(16.0);
            if ui.button("  New C++ file  ").clicked() { self.cmds.push(Cmd::NewCpp); }
            if ui.button("  C++ competitive template  ").clicked() { self.cmds.push(Cmd::NewCppTemplate); }
            if ui.button("  Open file…  ").clicked() { self.cmds.push(Cmd::Open); }
            if ui.button("  Open folder as project…  ").clicked() { self.cmds.push(Cmd::OpenFolder); }
        });
    }

    fn dialogs(&mut self, ctx: &egui::Context) {
        // unsaved changes
        if let Some(i) = self.pending_close {
            let mut done = false;
            egui::Window::new("Unsaved changes").collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
                ui.label(format!("Save changes to \"{}\"?", self.tabs.get(i).map(|t| t.title.as_str()).unwrap_or("")));
                ui.horizontal(|ui| {
                    if ui.button("Save").clicked() {
                        if self.save_tab(i, false) { self.close_tab(i); }
                        done = true;
                    }
                    if ui.button("Don't save").clicked() { self.close_tab(i); done = true; }
                    if ui.button("Cancel").clicked() { done = true; }
                });
            });
            if done { self.pending_close = None; }
        }

        if self.find.open {
            let mut open = true;
            let mut action = 0u8;
            egui::Window::new("Find / Replace").open(&mut open).collapsible(false).resizable(false).anchor(Align2::RIGHT_TOP, [-16.0, 90.0]).show(ctx, |ui| {
                egui::Grid::new("fr").num_columns(2).show(ui, |ui| {
                    ui.label("Find:");
                    let r = ui.add(TextEdit::singleline(&mut self.find.needle).desired_width(220.0));
                    if self.find.focus { r.request_focus(); self.find.focus = false; }
                    if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) { action = 1; r.request_focus(); }
                    ui.end_row();
                    ui.label("Replace:");
                    ui.add(TextEdit::singleline(&mut self.find.replace).desired_width(220.0));
                    ui.end_row();
                });
                ui.checkbox(&mut self.find.case, "Match case");
                ui.horizontal(|ui| {
                    if ui.button("◀ Prev").clicked() { action = 2; }
                    if ui.button("Next ▶").clicked() { action = 1; }
                    if ui.button("Replace").clicked() { action = 3; }
                    if ui.button("Replace all").clicked() { action = 4; }
                    if ui.button("Find all").clicked() { action = 5; }
                });
                if !self.find.status.is_empty() {
                    ui.label(RichText::new(&self.find.status).weak());
                }
            });
            self.find.open = open;
            match action {
                1 => self.find_next(ctx, false),
                2 => self.find_next(ctx, true),
                3 => self.replace_one(ctx),
                4 => self.replace_all(),
                5 => self.find_all(),
                _ => {}
            }
        }

        if self.show_settings {
            let mut open = true;
            let mut changed_theme = None;
            egui::Window::new("Settings").open(&mut open).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
                egui::Grid::new("set").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                    ui.label("C++ compiler:");
                    ui.add(TextEdit::singleline(&mut self.cxx).desired_width(220.0));
                    ui.end_row();
                    ui.label("C compiler:");
                    ui.add(TextEdit::singleline(&mut self.cc).desired_width(220.0));
                    ui.end_row();
                    ui.label("C++ standard:");
                    egui::ComboBox::from_id_salt("std").selected_text(&self.std).show_ui(ui, |ui| {
                        for s in ["c++11", "c++14", "c++17", "c++20", "c++23"] {
                            ui.selectable_value(&mut self.std, s.to_string(), s);
                        }
                    });
                    ui.end_row();
                    ui.label("Extra flags:");
                    ui.add(TextEdit::singleline(&mut self.extra_flags).desired_width(220.0).hint_text("e.g. -O2 -DONLINE_JUDGE"));
                    ui.end_row();
                    ui.label("Font size:");
                    ui.add(egui::Slider::new(&mut self.font_size, 8.0..=40.0));
                    ui.end_row();
                    ui.label("Theme:");
                    ui.horizontal(|ui| {
                        let mut k = self.theme_kind;
                        ui.radio_value(&mut k, ThemeKind::Light, "Light");
                        ui.radio_value(&mut k, ThemeKind::Dark, "Dark");
                        if k != self.theme_kind { changed_theme = Some(k); }
                    });
                    ui.end_row();
                });
            });
            if changed_theme.is_some() { self.cmds.push(Cmd::ToggleTheme); }
            self.show_settings = open;
        }

        if self.show_about {
            egui::Window::new("About RustBlocks").open(&mut self.show_about).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
                ui.label(RichText::new("RustBlocks 0.1.0").strong().size(18.0));
                ui.label("A lightweight Code::Blocks-style IDE written in Rust with egui.");
                ui.label("Light mode and VS Code Dark+ mode. Builds C/C++ with g++ and Rust with rustc.");
                ui.label("MIT licensed. Not affiliated with the Code::Blocks project.");
            });
        }
    }
}

/// Auto-indent on Enter and 4 spaces on Tab (before the TextEdit sees the keys).
fn handle_keys(ui: &mut Ui, id: Id, tab: &mut Tab) {
    if !ui.memory(|m| m.has_focus(id)) {
        return;
    }
    let enter = ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
    let tab_key = !enter && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Tab));
    if !enter && !tab_key {
        return;
    }
    let ctx = ui.ctx().clone();
    let mut st = TextEditState::load(&ctx, id).unwrap_or_default();
    let end = tab.text.chars().count();
    let r = st.cursor.char_range().unwrap_or(CCursorRange::one(CCursor::new(end)));
    let (a, b) = (r.primary.index.min(r.secondary.index), r.primary.index.max(r.secondary.index));
    let (ba, bb) = (char_to_byte(&tab.text, a), char_to_byte(&tab.text, b));
    let (insert, cursor_after, extra_after) = if tab_key {
        ("    ".to_string(), 4usize, String::new())
    } else {
        let ls = tab.text[..ba].rfind('\n').map_or(0, |p| p + 1);
        let line = &tab.text[ls..ba];
        let indent: String = line.chars().take_while(|c| *c == ' ').collect();
        let opens = line.trim_end().ends_with('{') || line.trim_end().ends_with('(') && false;
        let next_close = tab.text[bb..].starts_with('}');
        let mut ins = format!("\n{indent}");
        let mut cur = ins.chars().count();
        if opens {
            ins.push_str("    ");
            cur += 4;
        }
        let extra = if opens && next_close { format!("\n{indent}") } else { String::new() };
        (ins, cur, extra)
    };
    let full = format!("{insert}{extra_after}");
    tab.text.replace_range(ba..bb, &full);
    tab.dirty = true;
    st.cursor.set_char_range(Some(CCursorRange::one(CCursor::new(a + cursor_after))));
    st.store(&ctx, id);
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_messages();
        if self.busy {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
        self.shortcuts(ctx);

        // window title like Code::Blocks: "main.cpp [Project] - RustBlocks"
        let title = match self.tabs.get(self.active) {
            Some(t) => match &self.project {
                Some(p) => format!("{} [{}] - RustBlocks", t.title, p.name),
                None => format!("{} - RustBlocks", t.title),
            },
            None => "RustBlocks".to_string(),
        };
        if title != self.last_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.last_title = title;
        }

        let th = self.theme;
        egui::TopBottomPanel::bottom("status")
            .exact_height(24.0)
            .frame(egui::Frame::none().fill(th.status_bg).inner_margin(Margin::symmetric(8.0, 3.0)))
            .show(ctx, |ui| self.status_bar(ui));

        if self.show_bottom {
            egui::TopBottomPanel::bottom("logs")
                .resizable(true)
                .default_height(170.0)
                .min_height(70.0)
                .frame(egui::Frame::none().fill(th.chrome).inner_margin(Margin::same(6.0)).stroke(Stroke::new(1.0_f32, th.border)))
                .show(ctx, |ui| self.bottom_panel(ui));
        }

        egui::TopBottomPanel::top("menu").frame(egui::Frame::none().fill(th.chrome).inner_margin(Margin::symmetric(6.0, 2.0))).show(ctx, |ui| self.menu_bar(ui));
        egui::TopBottomPanel::top("toolbar")
            .frame(egui::Frame::none().fill(th.chrome).inner_margin(Margin::symmetric(6.0, 3.0)).stroke(Stroke::new(1.0_f32, th.border)))
            .show(ctx, |ui| self.toolbar(ui));

        if self.show_left {
            egui::SidePanel::left("management")
                .resizable(true)
                .default_width(210.0)
                .min_width(120.0)
                .frame(egui::Frame::none().fill(th.chrome).inner_margin(Margin::same(6.0)).stroke(Stroke::new(1.0_f32, th.border)))
                .show(ctx, |ui| self.left_panel(ui));
        }

        egui::CentralPanel::default().frame(egui::Frame::none().fill(th.editor_bg)).show(ctx, |ui| {
            if self.tabs.is_empty() {
                self.welcome(ui);
            } else {
                self.tab_bar(ui);
                self.editor(ui);
            }
        });

        self.dialogs(ctx);
        self.run_cmds(ctx);
        let _ = (Rounding::ZERO, Color32::WHITE);
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        storage.set_string("theme", self.theme_kind.as_str().into());
        storage.set_string("font", self.font_size.to_string());
        storage.set_string("release", if self.release { "1" } else { "0" }.into());
        storage.set_string("std", self.std.clone());
        storage.set_string("extra", self.extra_flags.clone());
        storage.set_string("cxx", self.cxx.clone());
        storage.set_string("cc", self.cc.clone());
        storage.set_string("project", self.project.as_ref().map(|p| p.root.display().to_string()).unwrap_or_default());
        let files: Vec<String> = self.tabs.iter().filter_map(|t| t.path.as_ref().map(|p| p.display().to_string())).collect();
        storage.set_string("files", files.join("\n"));
    }
}

fn main() -> eframe::Result {
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([640.0, 400.0])
            .with_title("RustBlocks"),
        ..Default::default()
    };
    eframe::run_native("RustBlocks", opts, Box::new(|cc| Ok(Box::new(App::new(cc)))))
}
