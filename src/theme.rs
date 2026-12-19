use eframe::egui::{self, Color32, Stroke};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ThemeKind {
    Light,
    Dark,
}

impl ThemeKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ThemeKind::Light => "light",
            ThemeKind::Dark => "dark",
        }
    }
    pub fn from_str(s: &str) -> Self {
        if s == "dark" {
            ThemeKind::Dark
        } else {
            ThemeKind::Light
        }
    }
}

#[derive(Clone, Copy)]
pub struct Syntax {
    pub keyword: Color32,
    pub control: Color32,
    pub ty: Color32,
    pub string: Color32,
    pub number: Color32,
    pub comment: Color32,
    pub preproc: Color32,
    pub function: Color32,
    pub ident: Color32,
    pub operator: Color32,
    pub macro_: Color32,
}

#[derive(Clone, Copy)]
pub struct Theme {
    pub kind: ThemeKind,
    pub chrome: Color32,
    pub chrome_alt: Color32,
    pub editor_bg: Color32,
    pub editor_fg: Color32,
    pub gutter_bg: Color32,
    pub gutter_fg: Color32,
    pub gutter_fg_active: Color32,
    pub border: Color32,
    pub selection: Color32,
    pub accent: Color32,
    pub status_bg: Color32,
    pub status_fg: Color32,
    pub tab_active_bg: Color32,
    pub tab_inactive_bg: Color32,
    pub tab_active_fg: Color32,
    pub tab_inactive_fg: Color32,
    pub hover: Color32,
    pub error: Color32,
    pub warning: Color32,
    pub info: Color32,
    pub current_line: Color32,
    pub syntax: Syntax,
}

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

impl Theme {
    pub fn new(kind: ThemeKind) -> Self {
        match kind {
            // Code::Blocks-like light chrome, VS Code "Light+" syntax colours.
            ThemeKind::Light => Theme {
                kind,
                chrome: rgb(0xf0, 0xf0, 0xf0),
                chrome_alt: rgb(0xf8, 0xf8, 0xf8),
                editor_bg: rgb(0xff, 0xff, 0xff),
                editor_fg: rgb(0x00, 0x00, 0x00),
                gutter_bg: rgb(0xf0, 0xf0, 0xf0),
                gutter_fg: rgb(0x23, 0x78, 0x93),
                gutter_fg_active: rgb(0x0b, 0x21, 0x6f),
                border: rgb(0xc8, 0xc8, 0xc8),
                selection: rgb(0xad, 0xd6, 0xff),
                accent: rgb(0x00, 0x78, 0xd4),
                status_bg: rgb(0xf0, 0xf0, 0xf0),
                status_fg: rgb(0x00, 0x00, 0x00),
                tab_active_bg: rgb(0xff, 0xff, 0xff),
                tab_inactive_bg: rgb(0xe4, 0xe4, 0xe4),
                tab_active_fg: rgb(0x00, 0x00, 0x00),
                tab_inactive_fg: rgb(0x55, 0x55, 0x55),
                hover: rgb(0xdd, 0xe8, 0xf5),
                error: rgb(0xcd, 0x31, 0x31),
                warning: rgb(0xbf, 0x88, 0x03),
                info: rgb(0x00, 0x00, 0xcd),
                current_line: rgb(0xf3, 0xf3, 0xf3),
                syntax: Syntax {
                    keyword: rgb(0x00, 0x00, 0xff),
                    control: rgb(0xaf, 0x00, 0xdb),
                    ty: rgb(0x26, 0x7f, 0x99),
                    string: rgb(0xa3, 0x15, 0x15),
                    number: rgb(0x09, 0x86, 0x58),
                    comment: rgb(0x00, 0x80, 0x00),
                    preproc: rgb(0xaf, 0x00, 0xdb),
                    function: rgb(0x79, 0x5e, 0x26),
                    ident: rgb(0x00, 0x10, 0x80),
                    operator: rgb(0x00, 0x00, 0x00),
                    macro_: rgb(0x8f, 0x08, 0xc4),
                },
            },
            // VS Code "Dark+" look.
            ThemeKind::Dark => Theme {
                kind,
                chrome: rgb(0x25, 0x25, 0x26),
                chrome_alt: rgb(0x33, 0x33, 0x33),
                editor_bg: rgb(0x1e, 0x1e, 0x1e),
                editor_fg: rgb(0xd4, 0xd4, 0xd4),
                gutter_bg: rgb(0x1e, 0x1e, 0x1e),
                gutter_fg: rgb(0x85, 0x85, 0x85),
                gutter_fg_active: rgb(0xc6, 0xc6, 0xc6),
                border: rgb(0x3c, 0x3c, 0x3c),
                selection: rgb(0x26, 0x4f, 0x78),
                accent: rgb(0x00, 0x7a, 0xcc),
                status_bg: rgb(0x00, 0x7a, 0xcc),
                status_fg: rgb(0xff, 0xff, 0xff),
                tab_active_bg: rgb(0x1e, 0x1e, 0x1e),
                tab_inactive_bg: rgb(0x2d, 0x2d, 0x2d),
                tab_active_fg: rgb(0xff, 0xff, 0xff),
                tab_inactive_fg: rgb(0x96, 0x96, 0x96),
                hover: rgb(0x2a, 0x2d, 0x2e),
                error: rgb(0xf4, 0x87, 0x71),
                warning: rgb(0xcc, 0xa7, 0x00),
                info: rgb(0x75, 0xbe, 0xff),
                current_line: rgb(0x28, 0x28, 0x28),
                syntax: Syntax {
                    keyword: rgb(0x56, 0x9c, 0xd6),
                    control: rgb(0xc5, 0x86, 0xc0),
                    ty: rgb(0x4e, 0xc9, 0xb0),
                    string: rgb(0xce, 0x91, 0x78),
                    number: rgb(0xb5, 0xce, 0xa8),
                    comment: rgb(0x6a, 0x99, 0x55),
                    preproc: rgb(0xc5, 0x86, 0xc0),
                    function: rgb(0xdc, 0xdc, 0xaa),
                    ident: rgb(0x9c, 0xdc, 0xfe),
                    operator: rgb(0xd4, 0xd4, 0xd4),
                    macro_: rgb(0xbd, 0x63, 0xc5),
                },
            },
        }
    }

    pub fn is_dark(&self) -> bool {
        self.kind == ThemeKind::Dark
    }

    /// Push this theme into egui's global style.
    pub fn apply(&self, ctx: &egui::Context) {
        let mut v = if self.is_dark() {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        v.panel_fill = self.chrome;
        v.window_fill = self.chrome_alt;
        v.extreme_bg_color = self.editor_bg;
        v.faint_bg_color = self.hover;
        v.code_bg_color = self.editor_bg;
        v.hyperlink_color = self.accent;
        v.window_stroke = Stroke::new(1.0_f32, self.border);
        v.selection.bg_fill = self.selection;
        v.selection.stroke = Stroke::new(1.0_f32, self.accent);
        v.window_rounding = 2.0.into();
        v.menu_rounding = 2.0.into();

        let w = &mut v.widgets;
        w.noninteractive.bg_fill = self.chrome;
        w.noninteractive.bg_stroke = Stroke::new(1.0_f32, self.border);
        w.noninteractive.fg_stroke = Stroke::new(1.0_f32, self.editor_fg);
        w.inactive.bg_fill = self.chrome;
        w.inactive.weak_bg_fill = Color32::TRANSPARENT;
        w.inactive.fg_stroke = Stroke::new(1.0_f32, self.editor_fg);
        w.hovered.bg_fill = self.hover;
        w.hovered.weak_bg_fill = self.hover;
        w.hovered.bg_stroke = Stroke::new(1.0_f32, self.accent);
        w.hovered.fg_stroke = Stroke::new(1.0_f32, self.editor_fg);
        w.active.bg_fill = self.selection;
        w.active.weak_bg_fill = self.selection;
        w.active.fg_stroke = Stroke::new(1.0_f32, self.editor_fg);
        w.open.bg_fill = self.hover;
        w.open.weak_bg_fill = self.hover;
        for s in [
            &mut w.noninteractive,
            &mut w.inactive,
            &mut w.hovered,
            &mut w.active,
            &mut w.open,
        ] {
            s.rounding = 2.0.into();
        }
        ctx.set_visuals(v);

        ctx.style_mut(|s| {
            s.spacing.item_spacing = egui::vec2(6.0, 4.0);
            s.spacing.button_padding = egui::vec2(6.0, 3.0);
        });
    }
}
