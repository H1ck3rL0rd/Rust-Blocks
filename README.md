# RustBlocks

A lightweight **Code::Blocks-style IDE written in Rust** ([egui](https://github.com/emilk/egui)).
Same familiar layout (menu, toolbar, *Management* panel, editor tabs, *Logs & others*, status bar),
with a **Light** mode and a **VS Code Dark+** mode.

> Not affiliated with the Code::Blocks project. No Code::Blocks source code is used; only the layout is inspired by it.

## Features

- Editor with fixed line-number gutter, current-line highlight, C/C++ and Rust syntax highlighting
- **Light** and **Dark (VS Code Dark+)** themes — switch with the ☀/🌙 toolbar button or *View → Theme*
- Tabs, Find / Replace / Find all, auto-indent, Tab = 4 spaces, zoom
- Projects: open a folder, or open a Code::Blocks `.cbp` file (source list is read from it)
- **Build & Run** with `g++` / `gcc` (C/C++) or `rustc` (Rust); Debug / Release targets, C++ standard selectable (default: latest, C++23)
- Build log + clickable *Build messages* (jump to the error line)
- Program runs in a real console window so `cin` works (good for online-judge practice)
- C++ competitive-programming template under *File → New*
- Reads/writes UTF-8 and Windows-1252, keeps CRLF/LF line endings

## Requirements

- [Rust](https://rustup.rs) (stable) to build RustBlocks
- A C++ compiler on `PATH` (e.g. MinGW-w64 `g++` on Windows — the one bundled with Code::Blocks works)

## Build & run

```bash
git clone https://github.com/H1ck3rL0rd/Rust-Blocks
cd Rust-Blocks
cargo run --release
```

The binary is `target/release/rustblocks` (`.exe` on Windows). You can also pass files:
`rustblocks main.cpp`, `rustblocks --light`, `rustblocks --dark`.

## Shortcuts

| Action | Key |
|---|---|
| New / Open / Save / Save all | Ctrl+N / Ctrl+O / Ctrl+S / Ctrl+Shift+S |
| Open folder as project | Ctrl+Shift+O |
| Find / Replace | Ctrl+F |
| Build / Run / Build and run | Ctrl+F9 / Ctrl+F10 / F9 |
| Rebuild / Stop | Ctrl+Shift+F9 / Ctrl+F2 |
| Close tab / Zoom | Ctrl+W / Ctrl +, Ctrl - |

## Notes

- Tab characters in opened files are converted to 4 spaces.
- Roadmap: debugger (gdb), code completion, multi-compiler profiles, Cargo projects.

## License

MIT — see [LICENSE](LICENSE).

---

## Azərbaycanca

**RustBlocks** — Rust dilində yazılmış, Code::Blocks-a bənzər yüngül IDE-dir. İnterfeys eynidir
(menyu, alətlər paneli, sol *Management* paneli, tab-lar, aşağıda *Logs & others*, status sətri).
**Light** və **VS Code Dark+** rejimləri var. C/C++ (`g++`) və Rust (`rustc`) üçün **Build & Run** işləyir,
proqram real konsolda açılır, ona görə `cin` ilə giriş verə bilərsən.

Quraşdırma: [rustup.rs](https://rustup.rs) saytından Rust-ı qur, sonra `cargo run --release`.
