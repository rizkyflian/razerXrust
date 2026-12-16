//! Settings forms and the interactive input map.

#![allow(non_snake_case, unsafe_op_in_unsafe_fn)]

use windows_sys::Win32::Foundation::{POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::HDC;

use super::draw::theme::*;
use super::draw::*;
use super::{FontKind, Id, Kind, Layer, Page, TileArt, TileItem, Ui, Widget};
use crate::accel::Mode;
use crate::config::{MacroConfig, parse_button};
use crate::device::{CLICK_CODES, DeviceSpec, PhysicalButton, TURBO_MAX, TURBO_MIN};
use crate::macros::{self, Playback};

/// Card padding, the label column of a settings row, and the row heights.
const PAD: i32 = 16;

const ROW_H: i32 = 48;
const ROW_H_SUB: i32 = 64;
/// Control heights.
const BUTTON_H: i32 = 32;
const CHIP_H: i32 = 28;
/// Game tile size (2:3 cover) and the gap of the grid.
const TILE_W: i32 = 150;
const TILE_H: i32 = 212;
const TILE_GAP: i32 = 16;

/// Builds widgets top to bottom in logical pixels, grouping them in cards.
pub struct Form {
    scale: f32,
    dc: HDC,
    body: windows_sys::Win32::Graphics::Gdi::HFONT,
    x: i32,
    w: i32,
    y: i32,
    widgets: Vec<Widget>,
    section_open: bool,
    /// The divider under the last settings row, removed when its card closes.
    last_divider: Option<usize>,
}

impl Form {
    pub fn new(scale: f32, dc: HDC, fonts: &Fonts, x: i32, w: i32) -> Form {
        Form {
            scale,
            dc,
            body: fonts.body,
            x: (x as f32 / scale) as i32,
            w: (w as f32 / scale) as i32,
            y: 24,
            widgets: Vec::new(),
            section_open: false,
            last_divider: None,
        }
    }

    /// Right edge of the content inside a card.
    fn right(&self) -> i32 {
        self.x + self.w - PAD
    }

    /// Hairline under a settings row (dropped again if it is the card's last row).
    fn divider(&mut self, y: i32) {
        let i = self.push(Id::None, self.x + PAD, y, self.w - 2 * PAD, 1, Kind::Line);
        self.last_divider = Some(i);
    }

    fn s(&self, v: i32) -> i32 {
        (v as f32 * self.scale).round() as i32
    }

    fn measure(&self, font: windows_sys::Win32::Graphics::Gdi::HFONT, t: &str) -> i32 {
        (unsafe { text_width(self.dc, font, t) } as f32 / self.scale).ceil() as i32
    }

    fn push(&mut self, id: Id, x: i32, y: i32, w: i32, h: i32, kind: Kind) -> usize {
        self.widgets.push(Widget { id, rect: rect(self.s(x), self.s(y), self.s(w), self.s(h)), kind, fixed: false });
        self.widgets.len() - 1
    }

    fn label_width(&self) -> i32 {
        (self.w * 2 / 5).min(400)
    }

    fn cx(&self) -> i32 {
        self.x + PAD + self.label_width()
    }

    fn cw(&self) -> i32 {
        self.w - 2 * PAD - self.label_width()
    }

    /// Start a new card with a section title; closes the previous one.
    pub fn section(&mut self, title: &str) {
        self.section_icon(title, None);
    }

    /// Card with a title: Body strong, sentence case, no icon and no rule.
    /// The icon argument is kept for the call sites but not drawn.
    pub fn section_icon(&mut self, title: &str, _icon: Option<Icon>) {
        self.close_card();
        self.section_open = true;
        self.push(Id::None, self.x + PAD, self.y, self.w - 2 * PAD, 1, Kind::Line);
        self.y += 12;
        self.push(
            Id::None,
            self.x + PAD,
            self.y,
            self.w - 2 * PAD,
            24,
            Kind::Text { text: title.to_string(), font: FontKind::Bold, color: TEXT, flags: DT_ROW },
        );
        self.y += 28;
    }

    /// A grid of game tiles, as many per row as fit.
    pub fn tiles(&mut self, items: Vec<TileItem>) {
        if items.is_empty() {
            return;
        }
        let cols = ((self.w - 2 * PAD + TILE_GAP) / (TILE_W + TILE_GAP)).max(1) as usize;
        let n = items.len();
        self.y += 4;
        for (k, it) in items.into_iter().enumerate() {
            let col = (k % cols) as i32;
            let x = self.x + PAD + col * (TILE_W + TILE_GAP);
            self.push(it.id, x, self.y, TILE_W, TILE_H, Kind::Tile { title: it.title, sub: it.sub, badge: it.badge, art: it.art, selected: it.selected });
            if k % cols == cols - 1 || k + 1 == n {
                self.y += TILE_H + TILE_GAP;
            }
        }
    }

    fn close_card(&mut self) {
        if std::mem::take(&mut self.section_open) {
            if let Some(d) = self.last_divider.take() {
                self.widgets[d].rect = rect(0, 0, 0, 0);
            }
            self.y += 8;
            self.y += 12;
        }
    }

    pub fn finish(mut self) -> (Vec<Widget>, i32) {
        self.close_card();
        let h = self.s(self.y);
        (self.widgets, h)
    }

    /// Settings row: title in Body strong, description in Caption,
    /// a divider underneath; the caller puts the control at the right. Returns the row height.
    fn label(&mut self, title: &str, sub: &str) -> i32 {
        let h = if sub.is_empty() {
            ROW_H
        } else {
            // The description wraps inside the label column; the row grows with it.
            let lines = (self.measure(self.body, sub) * 12 / 14 / (self.label_width() - 16) + 1).clamp(1, 3);
            ROW_H_SUB + 16 * (lines - 1)
        };
        if sub.is_empty() {
            self.push(
                Id::None,
                self.x + PAD,
                self.y,
                self.label_width() - 10,
                h,
                Kind::Text { text: title.to_string(), font: FontKind::Bold, color: TEXT, flags: DT_ROW },
            );
        } else {
            self.push(
                Id::None,
                self.x + PAD,
                self.y + 12,
                self.label_width() - 16,
                20,
                Kind::Text { text: title.to_string(), font: FontKind::Bold, color: TEXT, flags: DT_ROW },
            );
            self.push(
                Id::None,
                self.x + PAD,
                self.y + 32,
                self.label_width() - 16,
                h - 40,
                Kind::Text { text: sub.to_string(), font: FontKind::Small, color: MUTED, flags: DT_LEFT_ | DT_WORDBREAK_ | DT_NOPREFIX_ | DT_END_ELLIPSIS_ },
            );
        }
        self.divider(self.y + h - 1);
        h
    }

    fn heading(&mut self, label: &str, value: &str) {
        for (text, font, color, h) in [(label, FontKind::Caps, TRACE, 20), (value, FontKind::Big, TEXT, 52)] {
            self.push(Id::None, self.x + PAD, self.y, self.w - 2 * PAD, h, Kind::Text { text: text.into(), font, color, flags: DT_ROW });
            self.y += h;
        }
    }

    pub fn note(&mut self, text: &str) {
        // Descriptions wrap at about 60 characters.
        let w = (self.w - 2 * PAD).min(560);
        let lines = (self.measure(self.body, text) / w.max(1) + 1).clamp(1, 4);
        let h = 16 * lines + 12;
        self.push(
            Id::None,
            self.x + PAD,
            self.y,
            w,
            h,
            Kind::Text { text: text.to_string(), font: FontKind::Small, color: MUTED, flags: DT_LEFT_ | DT_WORDBREAK_ | DT_NOPREFIX_ },
        );
        self.y += h;
    }

    pub fn info(&mut self, title: &str, value: &str) {
        self.push(
            Id::None,
            self.x + PAD,
            self.y,
            self.label_width() - 10,
            36,
            Kind::Text { text: title.to_string(), font: FontKind::Body, color: MUTED, flags: DT_ROW },
        );
        self.push(Id::None, self.cx(), self.y, self.cw(), 36, Kind::Text { text: value.to_string(), font: FontKind::Body, color: TEXT, flags: DT_ROW });
        self.divider(self.y + 35);
        self.y += 36;
    }

    /// An info row whose value starts with a clickable address; `rest` follows it as plain text.
    pub fn link(&mut self, title: &str, shown: &str, url: &'static str, rest: &str) {
        self.push(
            Id::None,
            self.x + PAD,
            self.y,
            self.label_width() - 10,
            36,
            Kind::Text { text: title.to_string(), font: FontKind::Body, color: MUTED, flags: DT_ROW },
        );
        let w = (self.measure(self.body, shown) + 2).min(self.cw());
        self.push(Id::Link(url), self.cx(), self.y, w, 36, Kind::Link { text: shown.to_string() });
        if !rest.is_empty() {
            let text = format!("  \u{b7}  {rest}");
            self.push(Id::None, self.cx() + w, self.y, self.cw() - w, 36, Kind::Text { text, font: FontKind::Body, color: TEXT, flags: DT_ROW });
        }
        self.divider(self.y + 35);
        self.y += 36;
    }

    pub fn toggle(&mut self, title: &str, sub: &str, on: bool, id: Id) {
        let h = self.label(title, sub);
        self.push(id, self.right() - 40, self.y + (h - 20) / 2, 40, 20, Kind::Toggle { on });
        self.y += h;
    }

    /// Chip spans for `options`, relative to the group's left edge; returns the spans and the total width.
    fn chip_spans(&self, options: &[String]) -> (Vec<(i32, i32)>, i32) {
        let mut xs = Vec::new();
        let mut x = 0;
        for o in options {
            let w = self.measure(self.body, o) + 24;
            xs.push((self.s(x), self.s(x + w)));
            x += w + 8;
        }
        (xs, (x - 8).max(0))
    }

    /// Chips right-aligned in a settings row.
    pub fn chips(&mut self, title: &str, sub: &str, options: &[String], selected: Option<usize>, id: Id) {
        let h = self.label(title, sub);
        let (xs, total) = self.chip_spans(options);
        let w = total.min(self.cw());
        self.push(id, self.right() - w, self.y + (h - CHIP_H) / 2, w, CHIP_H, Kind::Chips { options: options.to_vec(), selected, first: 0, xs });
        self.y += h;
    }

    /// Chips spanning the whole card width, with the title on its own line (for long option lists).
    pub fn chips_wide(&mut self, title: &str, options: &[String], selected: Option<usize>, id: Id) {
        if !title.is_empty() {
            self.push(
                Id::None,
                self.x + PAD,
                self.y,
                self.w - 2 * PAD,
                24,
                Kind::Text { text: title.to_string(), font: FontKind::Bold, color: TEXT, flags: DT_ROW },
            );
            self.y += 28;
        }
        let width = self.w - 2 * PAD;
        let mut first = 0;
        while first < options.len() {
            let mut xs = Vec::new();
            let mut x = 0;
            for option in &options[first..] {
                let w = (self.measure(self.body, option) + 18).min(width);
                if x + w > width {
                    break;
                }
                xs.push((self.s(x), self.s(x + w)));
                x += w + 4;
            }
            let end = first + xs.len();
            self.push(
                id,
                self.x + PAD,
                self.y,
                width,
                CHIP_H,
                Kind::Chips { options: options[first..end].to_vec(), selected: selected.and_then(|i| i.checked_sub(first)), first, xs },
            );
            self.y += CHIP_H + 4;
            first = end;
        }
        self.y += 6;
    }

    #[allow(clippy::too_many_arguments)]
    pub fn slider(&mut self, title: &str, sub: &str, min: i32, max: i32, step: i32, value: i32, fmt: fn(i32) -> String, id: Id) {
        self.slider_opt(title, sub, min, max, step, value, fmt, id, true);
    }

    /// Slider that can be greyed out (shown, but not adjustable).
    #[allow(clippy::too_many_arguments)]
    pub fn slider_opt(&mut self, title: &str, sub: &str, min: i32, max: i32, step: i32, value: i32, fmt: fn(i32) -> String, id: Id, enabled: bool) {
        let h = self.label(title, sub);
        self.push(
            id,
            self.cx(),
            self.y,
            self.cw(),
            h,
            Kind::Slider { min, max, step, value: value.clamp(min, max), fmt, ticks: Vec::new(), show_value: true, enabled },
        );
        self.y += h;
    }

    /// Warning line in amber with its icon, e.g. why a control above is greyed out.
    pub fn warning(&mut self, text: &str) {
        self.push(Id::None, self.x + PAD, self.y + 4, 16, 16, Kind::Icon { icon: Icon::Warning, color: WARN });
        self.push(
            Id::None,
            self.x + PAD + 24,
            self.y,
            self.w - 2 * PAD - 24,
            24,
            Kind::Text { text: text.to_string(), font: FontKind::Small, color: WARN, flags: DT_ROW },
        );
        self.y += 28;
    }

    /// Discrete slider with one tick label per step.
    pub fn ticks(&mut self, title: &str, sub: &str, labels: &[String], selected: usize, id: Id) {
        let h = self.label(title, sub).max(64);
        let n = labels.len().max(1) as i32;
        self.push(
            id,
            self.cx(),
            self.y,
            self.cw(),
            h,
            Kind::Slider {
                min: 0,
                max: n - 1,
                step: 1,
                value: (selected as i32).min(n - 1),
                fmt: |v| v.to_string(),
                ticks: labels.to_vec(),
                show_value: false,
                enabled: true,
            },
        );
        self.y += h;
    }

    /// A DPI stage row: radio (active stage), slider, and a box to type the value.
    /// With `y`, a second row for the vertical DPI follows (independent X/Y).
    pub fn stage(&mut self, i: usize, dpi: u16, y: Option<u16>, active: bool, selectable: bool, dpi_max: u16) {
        let h = ROW_H;
        let title = if selectable { format!("Stage {}", i + 1) } else { "Sensitivity".to_string() };
        let title = if y.is_some() { format!("{title}  ·  X") } else { title };
        let title = if active && selectable { format!("{title}  ·  Active") } else { title };
        if selectable {
            self.push(Id::StageActive(i), self.x + PAD, self.y, self.label_width() - 10, h, Kind::Radio { on: active, text: title });
        } else {
            self.push(Id::None, self.x + PAD, self.y, self.label_width() - 10, h, Kind::Text { text: title, font: FontKind::Bold, color: TEXT, flags: DT_ROW });
        }
        self.dpi_controls(Id::StageValue(i), dpi, h, dpi_max);
        self.y += h;
        if let Some(yd) = y {
            self.push(
                Id::None,
                self.x + PAD + 28,
                self.y,
                self.label_width() - 38,
                h,
                Kind::Text { text: "Y".to_string(), font: FontKind::Body, color: MUTED, flags: DT_ROW },
            );
            self.dpi_controls(Id::StageY(i), yd, h, dpi_max);
            self.y += h;
        }
        self.divider(self.y - 1);
    }

    fn dpi_controls(&mut self, id: Id, dpi: u16, h: i32, dpi_max: u16) {
        let edit_w = 88;
        self.push(
            id,
            self.cx(),
            self.y,
            self.cw() - edit_w - 16,
            h,
            Kind::Slider {
                min: 100,
                max: dpi_max as i32,
                step: 50,
                value: dpi as i32,
                fmt: |v| v.to_string(),
                ticks: Vec::new(),
                show_value: false,
                enabled: true,
            },
        );
        self.push(id, self.right() - edit_w, self.y + (h - BUTTON_H) / 2, edit_w, BUTTON_H, Kind::Edit { text: dpi.to_string(), numeric: true });
    }

    /// Acceleration curve plot (Dynamic Sensitivity); editable curves take an id.
    pub fn curve(&mut self, points: &[(u8, f32)], editable: bool, selected: Option<usize>) {
        let h = 230;
        let samples = crate::accel::curve(points).to_vec();
        let id = if editable { Id::Curve } else { Id::None };
        self.push(id, self.x + PAD, self.y, self.w - 2 * PAD, h, Kind::Curve { points: points.to_vec(), samples, editable, selected });
        self.y += h + 8;
    }

    pub fn edit(&mut self, title: &str, sub: &str, text: &str, numeric: bool, id: Id) {
        let h = self.label(title, sub);
        let w = self.cw().min(if numeric { 88 } else { 320 });
        self.push(id, self.right() - w, self.y + (h - BUTTON_H) / 2, w, BUTTON_H, Kind::Edit { text: text.to_string(), numeric });
        self.y += h;
    }

    /// A search box with its icon, full width of the card.
    pub fn search(&mut self, text: &str, id: Id) {
        self.push(Id::None, self.x + PAD + 4, self.y + (BUTTON_H - 16) / 2, 16, 16, Kind::Icon { icon: Icon::Search, color: MUTED });
        self.push(id, self.x + PAD + 28, self.y, (self.w - 2 * PAD - 28).min(320), BUTTON_H, Kind::Edit { text: text.to_string(), numeric: false });
        self.y += BUTTON_H + 12;
    }

    pub fn buttons(&mut self, items: &[(&str, Id, bool)]) {
        let mut x = self.x + PAD;
        self.y += 4;
        for (t, id, primary) in items {
            let icon = button_icon(*id, t);
            let w = (self.measure(self.body, t) + 24 + if icon.is_some() { 24 } else { 0 }).min(self.w - 2 * PAD);
            if x > self.x + PAD && x + w > self.right() {
                x = self.x + PAD;
                self.y += BUTTON_H + 4;
            }
            self.push(*id, x, self.y, w, BUTTON_H, Kind::Button { text: t.to_string(), primary: *primary, enabled: *id != Id::None, icon });
            x += w + 8;
        }
        self.y += BUTTON_H + 8;
    }

    pub fn battery(&mut self) {
        self.push(Id::None, self.x + PAD, self.y, self.w - 2 * PAD, 72, Kind::Battery);
        self.divider(self.y + 79);
        self.y += 80;
    }

    pub fn gap(&mut self, h: i32) {
        self.y += h;
    }

    /// One feature line on the Roadmap page: status pill, name, and a muted note.
    pub fn status(&mut self, st: Status, title: &str, note: &str) {
        let h = 36;
        let badge_w = 72;
        self.push(Id::None, self.x + PAD, self.y + 4, 16, 16 + 12, Kind::Icon { icon: st.icon(), color: st.color() });
        self.push(Id::None, self.x + PAD + 24, self.y + (h - 22) / 2, badge_w, 22, Kind::Badge { text: st.label().to_string(), color: st.color() });
        let title_x = self.x + PAD + 24 + badge_w + 12;
        let title_w = self.label_width() - badge_w - 36;
        self.push(Id::None, title_x, self.y, title_w, h, Kind::Text { text: title.to_string(), font: FontKind::Bold, color: TEXT, flags: DT_ROW });
        let note_x = title_x + title_w + 12;
        self.push(
            Id::None,
            note_x,
            self.y,
            (self.x + self.w - PAD - note_x).max(40),
            h,
            Kind::Text { text: note.to_string(), font: FontKind::Small, color: MUTED, flags: DT_ROW },
        );
        self.divider(self.y + h - 1);
        self.y += h;
    }
}

/// Icon in front of a button's label, by what the button does.
fn button_icon(id: Id, label: &str) -> Option<Icon> {
    Some(match id {
        Id::GameScan | Id::Refresh => Icon::Refresh,
        Id::GameBrowse | Id::OpenConfig => Icon::Folder,
        Id::GameRemove | Id::MacroDelete => Icon::Trash,
        Id::GameButtons => Icon::Mouse,
        Id::MacroNew | Id::MacroRecord => Icon::Record,
        Id::MacroStop => Icon::Stop,
        Id::Reimport => Icon::Sync,
        Id::Reapply => Icon::Check,
        Id::PairStart => Icon::Link,
        Id::PairCancel | Id::Unpair => Icon::Stop,
        Id::CurveAdd => Icon::Add,
        Id::CurveRemove => Icon::Trash,
        Id::None if label.starts_with("Scanning") => Icon::Refresh,
        _ => return None,
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Devices page: writes confirmed by an owner.
    Verified,
    /// Devices page: partly tested by an owner, writes need allow_unverified.
    Testing,
    /// Devices page: known from the device table only.
    ReadOnly,
}

impl Status {
    fn label(self) -> &'static str {
        match self {
            Status::Verified => "Verified",
            Status::Testing => "Testing",
            Status::ReadOnly => "Read-only",
        }
    }

    /// Colour is never the only signal: each state has an icon too.
    fn icon(self) -> Icon {
        match self {
            Status::Verified => Icon::Check,
            Status::Testing => Icon::Warning,
            Status::ReadOnly => Icon::Info,
        }
    }

    fn color(self) -> u32 {
        match self {
            Status::Verified => ACCENT,
            Status::Testing => WARN,
            Status::ReadOnly => MUTED,
        }
    }
}

// Pages

pub fn build(ui: &Ui, f: &mut Form) {
    if let Some(e) = ui.config_error() {
        f.section_icon("Config file problem", Some(Icon::Warning));
        f.note(&format!("{e}. Your file has not been replaced. Fix it, then reopen Settings."));
    }
    match ui.page {
        Page::Performance => performance(ui, f),
        Page::Calibration => calibration(ui, f),
        Page::Power => power(ui, f),
        Page::Games => games(ui, f),
        Page::Profiles => {
            let profiles = &ui.cfg.local_profiles;
            f.heading("ACTIVE LAYOUT", &profiles.active);
            f.note("Choose a layout, then Save. Game rules and macros are shared.");
            for (i, name) in profiles.others.keys().enumerate() {
                f.buttons(&[(name, Id::UseLayout(i), false)]);
            }
            f.section("Copy current layout");
            f.edit("Profile name", "For example, Work or FPS", &ui.layout_name, false, Id::LayoutName);
            f.buttons(&[("Create copy", Id::NewLayout, true)]);
            if !profiles.others.is_empty() {
                f.buttons(&[("Remove selected layout", Id::DeleteLayout, false)]);
            }
        }
        Page::Customize => customize(ui, f),
        Page::Devices => devices(ui, f),
        Page::Capabilities => capabilities(ui, f),
        Page::App => app(ui, f),
    }
}

fn hz_labels(rates: &[u16]) -> Vec<String> {
    rates.iter().map(|r| format!("{r}")).collect()
}

fn performance(ui: &Ui, f: &mut Form) {
    if ui.connected && !ui.spec.verified && !ui.last_good.device.allow_unverified.allows(ui.spec.product_id) {
        f.note("Read-only mouse. Enable writes in Devices to apply these values to the mouse.");
    }
    if ui.cfg.local_profiles.active != ui.last_good.local_profiles.active || ui.cfg.profile != ui.last_good.profile {
        f.note("Save or cancel the profile change before editing Performance.");
        return;
    }
    let cfg = &ui.cfg;
    let stage = cfg.dpi.active.saturating_sub(1) as usize;
    if let Some(dpi) = cfg.dpi.stages.get(stage) {
        let top = f.y;
        f.heading(&format!("STAGE {:02} / {:02}", stage + 1, cfg.dpi.stages.len()), &format!("{dpi} DPI"));
        let x = f.cx();
        let span = f.cw() / cfg.dpi.stages.len() as i32;
        let ceiling = cfg.dpi.stages.iter().copied().max().unwrap_or(*dpi);
        for (i, &value) in cfg.dpi.stages.iter().enumerate() {
            f.push(Id::StageActive(i), x + i as i32 * span, top, span, f.y - top, Kind::StageMark { dpi: value, ceiling, active: i == stage });
        }
        f.gap(20);
    }
    let (origin, full, top) = (f.x, f.w, f.y);
    let split = ui.spec.essential_2021();
    if split {
        f.w = full * 54 / 100;
    }
    f.section_icon("Sensitivity", Some(Icon::Speed));
    let staged = cfg.dpi.stages.len() > 1;
    let stage_hint = if split { "" } else { "Cycle through them with the mouse's DPI button" };
    f.toggle("Enable DPI stages", stage_hint, staged, Id::StagesEnabled);
    let xy = !cfg.dpi.y_stages.is_empty();
    f.toggle("Independent X and Y", "", xy, Id::XySplit);
    let y_of = |i: usize| if xy { cfg.dpi.y_stages.get(i).copied() } else { None };
    if staged {
        let counts: Vec<String> = (1..=5).map(|n| n.to_string()).collect();
        f.chips("Number of stages", "", &counts, Some(cfg.dpi.stages.len() - 1), Id::StageCount);
        f.gap(4);
        for (i, d) in cfg.dpi.stages.iter().enumerate() {
            f.stage(i, *d, y_of(i), cfg.dpi.active as usize == i + 1, true, ui.spec.dpi_max);
        }
        f.note(&format!("Select the stage to use now. Range 100 to {} DPI in steps of 50; type an exact value in the box.", ui.spec.dpi_max));
    } else {
        f.stage(0, cfg.dpi.stages[0], y_of(0), true, false, ui.spec.dpi_max);
        f.note(&format!("Range 100 to {} DPI in steps of 50; type an exact value in the box.", ui.spec.dpi_max));
    }

    if ui.spec.supports_acceleration {
        f.section_icon("Dynamic Sensitivity", Some(Icon::Sliders));
        let a = &cfg.acceleration;
        f.toggle("Enable Dynamic Sensitivity", "The mouse scales its sensitivity with how fast you move it (stored onboard)", a.enabled, Id::AccelOn);
        if a.enabled {
            let mode = a.mode().unwrap_or(Mode::Classic);
            let modes = [Mode::Classic, Mode::Natural, Mode::Jump, Mode::Custom].map(|m| m.label().to_string());
            f.chips("Curve", "", &modes, Some(mode as usize), Id::AccelMode);
            f.gap(4);
            if mode == Mode::Custom {
                f.curve(&a.curve, true, ui.curve_sel);
                let can_remove = a.curve.len() > 2 && ui.curve_sel.is_some_and(|i| i > 0);
                let can_add = a.curve.len() < crate::accel::MAX_CONTROL_POINTS;
                f.buttons(&[
                    ("Add point", if can_add { Id::CurveAdd } else { Id::None }, false),
                    ("Remove point", if can_remove { Id::CurveRemove } else { Id::None }, false),
                    ("Start from Classic", Id::CurveTemplate(0), false),
                    ("Natural", Id::CurveTemplate(1), false),
                    ("Jump", Id::CurveTemplate(2), false),
                ]);
                f.note("Drag the points: horizontal is the speed of the movement, vertical the sensitivity multiplier (0.1 to 1.5). The curve stays flat after the last point. Click a point, then \"Remove point\" to delete it.");
            } else {
                f.curve(&mode.template(), false, None);
                f.note("Classic, Natural and Jump are built into the mouse's firmware; the plot shows Synapse's drawing of each. Pick Custom to shape your own curve.");
            }
        }
    }
    let mut left_bottom = 0;
    if split {
        f.close_card();
        left_bottom = f.y;
        f.x += f.w;
        f.w = full - f.w;
        f.y = top;
    }
    f.section_icon("Polling rate", Some(Icon::Bolt));
    let rates: &[u16] = ui.spec.polling_rates;
    let sel = rates.iter().position(|r| *r == cfg.polling.rate).unwrap_or(0);
    let sub = if rates.iter().any(|r| *r > 1000) {
        "Reports per second. 4000 and 8000 need the HyperPolling dongle and use more battery"
    } else {
        "Reports per second"
    };
    f.ticks("Polling rate (Hz)", sub, &hz_labels(rates), sel, Id::Polling);

    if !ui.spec.lighting.is_empty() {
        lighting(ui, f);
    }

    if ui.spec.supports_rotation {
        f.section_icon("Rotation", Some(Icon::Sync));
        let on = cfg.sensor.rotation != 0;
        f.toggle("Enable rotation", "Compensate a tilted grip by rotating the sensor's axes", on, Id::RotationOn);
        if on {
            f.slider("Angle", "", -30, 30, 1, cfg.sensor.rotation as i32, |v| format!("{v}°"), Id::Rotation);
        }
    }
    if split {
        f.close_card();
        f.x = origin;
        f.w = full;
        f.y = f.y.max(left_bottom);
    }
}

/// Colour chips of the Lighting section: (label, rgb).
pub const LIGHT_COLORS: [(&str, [u8; 3]); 8] = [
    ("Red", [0xff, 0x00, 0x00]),
    ("Orange", [0xff, 0x60, 0x00]),
    ("Yellow", [0xff, 0xd0, 0x00]),
    ("Green", [0x00, 0xff, 0x40]),
    ("Cyan", [0x00, 0xd0, 0xff]),
    ("Blue", [0x00, 0x30, 0xff]),
    ("Purple", [0xa0, 0x00, 0xff]),
    ("White", [0xff, 0xff, 0xff]),
];

fn lighting(ui: &Ui, f: &mut Form) {
    use crate::lighting::Effect;
    let cfg = &ui.cfg;
    f.section_icon("Lighting", Some(Icon::Bolt));
    let mono = ui.spec.essential_2021();
    let mut kinds = vec!["Off".into(), "Static".into(), "Breathing".into()];
    if !mono {
        kinds.push("Spectrum".into());
    }
    for (i, (zone, _)) in ui.spec.lighting.iter().enumerate() {
        let title = match *zone {
            "logo" => "Logo",
            "wheel" => "Scroll wheel",
            z => z,
        };
        let e = cfg.lighting.zone(zone).and_then(|s| Effect::parse(s).ok());
        let sel = e.map(|e| match e {
            Effect::Off => 0,
            Effect::Static(_) => 1,
            Effect::Breathing(_) | Effect::BreathingRandom => 2,
            Effect::Spectrum => 3,
        });
        let sub = if e.is_none() { "Not set: the mouse keeps the effect it has" } else { "" };
        f.chips(title, sub, &kinds, sel, Id::LightEffect(i));
        if !mono && let Some(e @ (Effect::Static(_) | Effect::Breathing(_) | Effect::BreathingRandom)) = e {
            let mut colors: Vec<String> = LIGHT_COLORS.iter().map(|(l, _)| l.to_string()).collect();
            if !matches!(e, Effect::Static(_)) {
                colors.push("Random".into());
            }
            let csel = match e {
                Effect::BreathingRandom => Some(LIGHT_COLORS.len()),
                _ => e.color().and_then(|c| LIGHT_COLORS.iter().position(|(_, rgb)| *rgb == c)),
            };
            f.chips_wide("", &colors, csel, Id::LightColor(i));
        }
        f.gap(4);
    }
    f.slider("Brightness", "Every zone", 0, 100, 5, cfg.lighting.brightness.unwrap_or(100) as i32, |v| format!("{v} %"), Id::Brightness);
    if mono {
        f.note("This DeathAdder has a fixed LED colour.");
    } else {
        f.note("Stored in the mouse, so the lights look the same on any computer. Other colours: set \"static:#rrggbb\" in the config's [lighting] table.");
    }
}

/// "1600 DPI  ·  2000 Hz" for a profile's tile.
fn tile_summary(cfg: &crate::config::Config, g: &crate::config::GameConfig) -> String {
    let stage = match g.dpi_stage.and_then(|s| cfg.dpi.stages.get(s as usize - 1)) {
        Some(d) => format!("{d} DPI"),
        None => "DPI kept".to_string(),
    };
    let polling = match g.polling {
        Some(p) => format!("{p} Hz"),
        None => format!("{} Hz", cfg.polling.game_rate),
    };
    format!("{stage}  ·  {polling}")
}

/// Launcher name shown on a tile while hovering it.
fn badge_of(source: Option<&str>) -> &'static str {
    match source {
        Some("Steam") => "Steam",
        Some("Epic Games") => "Epic Games",
        Some("GOG") => "GOG",
        Some("Xbox") => "Xbox",
        Some("EA app") => "EA app",
        Some("Battle.net") => "Battle.net",
        Some("Riot") => "Riot",
        Some("Ubisoft Connect") => "Ubisoft Connect",
        Some("Rockstar") => "Rockstar",
        Some(_) => "Launcher",
        None => "Program",
    }
}

fn games(ui: &Ui, f: &mut Form) {
    let cfg = &ui.cfg;
    let rates: &[u16] = ui.spec.polling_rates;

    f.section_icon("Game profiles", Some(Icon::Game));
    if cfg.games.is_empty() {
        f.note("No game profiles yet. Click an installed game below, or add a program, to give it its own DPI stage, polling rate and buttons. The tray app switches the mouse to them while the game is in the foreground.");
    } else {
        f.note("Click a profile to change it. The tray app applies it about two seconds after the game takes the foreground and restores your normal settings when you leave it.");
    }
    let mut tiles: Vec<TileItem> = cfg
        .games
        .iter()
        .enumerate()
        .map(|(i, g)| TileItem {
            id: Id::GameRow(i),
            title: g.label(),
            sub: tile_summary(cfg, g),
            badge: badge_of(ui.game_source(g)),
            art: ui.profile_art(g),
            selected: ui.game_open && ui.sel_game == i,
        })
        .collect();
    // The last tile adds any program (games outside a launcher).
    tiles.push(TileItem { id: Id::GameBrowse, title: "Add a program".to_string(), sub: "Any .exe".to_string(), badge: "", art: TileArt::Add, selected: false });
    f.tiles(tiles);

    if let Some(g) = cfg.games.get(ui.sel_game).filter(|_| ui.game_open) {
        f.section_icon(&format!("Profile: {}", g.label()), Some(Icon::Sliders));
        game_settings(ui, f, g, rates);
    }

    f.section_icon("Installed games", Some(Icon::Folder));
    let free = ui.games_without_profile();
    let sources = ui.library_sources();
    if ui.scanning && ui.library.is_empty() {
        f.note("Looking for installed games...");
    } else if ui.library.is_empty() {
        f.note("No games found in Steam, Epic Games, GOG, EA app, Battle.net, Riot, Ubisoft Connect, Rockstar or the Xbox app.");
    } else {
        f.note(&format!("{} games found. Click one to create its profile.", ui.library.len()));
    }
    // Filter chips per launcher, with counts, then the search box.
    if !sources.is_empty() {
        let mut chips = vec![format!("All {}", ui.library.len())];
        chips.extend(sources.iter().map(|s| format!("{s} {}", ui.library.iter().filter(|l| l.source == *s).count())));
        let sel = ui.lib_source.and_then(|s| sources.iter().position(|x| *x == s)).map(|i| i + 1).unwrap_or(0);
        f.chips_wide("", &chips, Some(sel), Id::GameSource);
    }
    if free.len() > 8 {
        f.search(&ui.game_filter, Id::GameFilter);
    }
    let filter = ui.game_filter.trim().to_lowercase();
    let shown: Vec<TileItem> = free
        .into_iter()
        .filter(|j| filter.is_empty() || ui.library[*j].name.to_lowercase().contains(&filter))
        .filter(|j| ui.lib_source.is_none_or(|s| ui.library[*j].source == s))
        .map(|j| {
            let l = &ui.library[j];
            TileItem { id: Id::GameLib(j), title: l.name.clone(), sub: String::new(), badge: badge_of(Some(l.source)), art: TileArt::Lib(j), selected: false }
        })
        .collect();
    let none = shown.is_empty();
    f.tiles(shown);
    if none && (!filter.is_empty() || ui.lib_source.is_some()) {
        f.note("No game matches the search.");
    }
    f.buttons(&[(if ui.scanning { "Scanning..." } else { "Scan again" }, if ui.scanning { Id::None } else { Id::GameScan }, false)]);

    f.section_icon("In-game polling rate", Some(Icon::Bolt));
    let gsel = rates.iter().position(|r| *r == cfg.polling.game_rate).unwrap_or(0);
    f.ticks("Rate while gaming (Hz)", "Used by game profiles set to \"In-game rate\"", &hz_labels(rates), gsel, Id::GameRate);
    if !cfg.polling.games.is_empty() {
        f.edit("More programs", "Executable names, comma separated: they get the in-game rate only", &cfg.polling.games.join(", "), false, Id::GamesEdit);
    }
    f.note("Like Synapse's in-game polling rate. Higher rates use more battery, so the rate only goes up while a game is in the foreground.");
}

/// The settings of the open game profile.
fn game_settings(ui: &Ui, f: &mut Form, g: &crate::config::GameConfig, rates: &[u16]) {
    let cfg = &ui.cfg;
    let mut stages = vec!["Keep".to_string()];
    stages.extend((1..=cfg.dpi.stages.len()).map(|i| format!("Stage {i} ({})", cfg.dpi.stages[i - 1])));
    f.chips_wide("DPI stage while playing", &stages, Some(g.dpi_stage.map(|s| s as usize).filter(|s| *s <= cfg.dpi.stages.len()).unwrap_or(0)), Id::GameStage);
    if cfg.dpi.stages.len() < 2 {
        f.note("Only one DPI stage is set up. Enable DPI stages on the Performance page to give games their own sensitivity.");
    }
    let mut polls = vec![format!("In-game rate ({})", cfg.polling.game_rate)];
    polls.extend(rates.iter().map(|r| format!("{r} Hz")));
    let psel = g.polling.and_then(|p| rates.iter().position(|r| *r == p)).map(|i| i + 1).unwrap_or(0);
    f.chips_wide("Polling rate while playing", &polls, Some(psel), Id::GamePolling);
    f.edit("Name", "Shown here and in the tray tooltip", &g.label(), false, Id::GameName);
    let exe_sub = if g.dir.is_empty() { "Executable name, e.g. cs2.exe" } else { "Optional: every program in the game's folder already counts" };
    f.edit("Program", exe_sub, &g.exe, false, Id::GameExe);
    if !g.dir.is_empty() {
        f.info("Folder", &g.dir);
    }
    let n = g.buttons.len();
    f.info(
        "Buttons",
        &if n == 0 {
            "same as the Normal layout".to_string()
        } else {
            format!("{n} assignment{} of its own, the rest as in the Normal layout", if n == 1 { "" } else { "s" })
        },
    );
    f.buttons(&[("Edit button layout", Id::GameButtons, true), ("Remove profile", Id::GameRemove, false)]);
}

fn calibration(ui: &Ui, f: &mut Form) {
    use crate::sensor::{ASYM_LAND_MIN, ASYM_LIFT_MAX, ASYM_LIFT_MIN};
    let s = &ui.cfg.sensor;
    f.section_icon("Smart Tracking", Some(Icon::Track));
    let modes = ["Smart Tracking", "Keep current"].map(String::from);
    let sel = if s.tracking == "smart" { Some(0) } else { Some(1) };
    f.chips("Tracking", "The two lift-off modes Synapse offers for this mouse", &modes, sel, Id::TrackMode);
    if s.tracking != "smart" {
        f.note("The mouse keeps whatever lift-off setting is stored in it. Pick Smart Tracking to set it from here.");
        return;
    }
    f.toggle("Asymmetric cut-off", "Separate lift-off and landing levels instead of one distance", s.asymmetric, Id::Asym);
    if s.asymmetric {
        f.slider(
            "Lift-off",
            "Tracking stops at this level (low to high)",
            ASYM_LIFT_MIN as i32,
            ASYM_LIFT_MAX as i32,
            1,
            s.lift as i32,
            |v| v.to_string(),
            Id::Lift,
        );
        f.slider(
            "Landing",
            "Tracking resumes at this level, below the lift-off",
            ASYM_LAND_MIN as i32,
            (s.lift as i32 - 1).max(ASYM_LAND_MIN as i32),
            1,
            s.land as i32,
            |v| v.to_string(),
            Id::Land,
        );
        f.note("Same sliders as Synapse's Asymmetric Cut-off for this mouse (lift-off 2..26, landing 1..25, Synapse's defaults 13 / 12). The mouse accepts the values but cannot read them back, so they are rewritten on every apply.");
    } else {
        f.slider("Lift-off distance", "1 mm is the lowest the sensor supports", 1, 3, 1, s.lift as i32, |v| format!("{v} mm"), Id::Lift);
        f.note("Smart Tracking lets the sensor adapt to the surface by itself. Synapse offers no surface calibration or mouse-mat presets for this mouse, so neither does razerrust.");
    }
}

fn power(ui: &Ui, f: &mut Form) {
    let cfg = &ui.cfg;
    f.section_icon("Battery", Some(Icon::Battery));
    f.battery();
    f.slider(
        "Battery notification",
        "The tray app pops a notification at this level",
        5,
        50,
        1,
        cfg.tray.notify_percent as i32,
        |v| format!("{v} %"),
        Id::NotifyPercent,
    );

    f.section_icon("Power saving", Some(Icon::Power));
    f.slider(
        "Idle sleep",
        "Sleep after this much inactivity (wakes on the first movement)",
        1,
        15,
        1,
        (cfg.power.idle_seconds / 60) as i32,
        |v| if v == 1 { "1 minute".to_string() } else { format!("{v} minutes") },
        Id::Idle,
    );
    // Same rule as Synapse: the firmware only honours low power mode at 1000 Hz or less.
    let lpm_ok = cfg.polling.rate <= 1000;
    f.slider_opt(
        "Low power mode",
        "When wireless, the mouse enters low power mode once the battery is below this level",
        5,
        100,
        5,
        cfg.power.low_battery_percent as i32,
        |v| format!("{v} %"),
        Id::LowBattery,
        lpm_ok,
    );
    if !lpm_ok {
        f.warning("Low power mode is not supported at polling rates of 2000 Hz and above. Lower the polling rate to use it.");
    }

    if ui.wireless && ui.spec.pairing {
        f.section_icon("HyperPolling wireless dongle", Some(Icon::Wifi));
        let leds = ["Battery status", "Polling rate", "Off"].map(String::from);
        f.chips("Indicator LED", "What the light on the dongle shows", &leds, Some((cfg.dongle.led as usize).clamp(1, 3) - 1), Id::DongleLed);
    }
}

pub const CATEGORIES: [&str; 11] = ["Default", "Mouse", "Keyboard", "DPI", "Multimedia", "System", "Macro", "Program", "Text", "Disabled", "Hypershift"];
pub const CAT_MOUSE: usize = 1;
pub const CAT_KEYBOARD: usize = 2;
pub const CAT_SYSTEM: usize = 5;
pub const CAT_MACRO: usize = 6;
/// Start a program: a one-step `launch:` macro played by the tray app.
pub const CAT_LAUNCH: usize = 7;
/// Type a text: a one-step `text:` macro played by the tray app.
pub const CAT_TEXT: usize = 8;
pub const CAT_DISABLED: usize = 9;
pub const CAT_HYPERSHIFT: usize = 10;

/// The single software step of a macro bound by the Program or Text function:
/// (`launch` or `text`, its value), when the assignment is exactly that.
pub fn software_step(spec: Option<&str>, macros_: &[MacroConfig]) -> Option<(&'static str, String)> {
    let (id, _) = parse_button(spec?).ok().flatten().and_then(|f| f.macro_binding())?;
    let m = macros_.iter().find(|m| m.id == id)?;
    if m.events.len() != 1 {
        return None;
    }
    if let Some(p) = m.events[0].strip_prefix("launch:") {
        return Some(("launch", p.to_string()));
    }
    if let Some(t) = m.events[0].strip_prefix("text:") {
        return Some(("text", t.to_string()));
    }
    None
}

pub fn category_of(spec: Option<&str>, macros_: &[MacroConfig]) -> usize {
    match software_step(spec, macros_) {
        Some(("launch", _)) => return CAT_LAUNCH,
        Some(("text", _)) => return CAT_TEXT,
        _ => {}
    }
    match spec {
        None | Some("default") => 0,
        Some(s) if s.starts_with("mouse:") || s.starts_with("turbo:") || s == "double-click" => CAT_MOUSE,
        Some(s) if s.starts_with("key:") || s.starts_with("turbo-key:") => CAT_KEYBOARD,
        Some(s) if s.starts_with("dpi") || s.starts_with("clutch:") => 3,
        Some(s) if s.starts_with("profile-") => CAT_SYSTEM,
        Some(s) if s.starts_with("media:") => 4,
        Some(s) if s.starts_with("system:") => CAT_SYSTEM,
        Some(s) if s.starts_with("macro") => CAT_MACRO,
        Some("hypershift") => CAT_HYPERSHIFT,
        Some("disabled") => CAT_DISABLED,
        _ => 0,
    }
}

/// Playback options in the order of the chips on the Customize page.
pub const PLAYBACKS: [&str; 5] = ["Play once", "N times", "While held", "Toggle", "Sequence"];

pub fn playback_index(p: Playback) -> usize {
    match p {
        Playback::Times(1) => 0,
        Playback::Times(_) => 1,
        Playback::Held => 2,
        Playback::Toggle => 3,
        Playback::Sequence => 4,
    }
}

/// Split a turbo assignment into its plain form and the repeat rate:
/// `turbo:left:10` -> (`mouse:left`, Some(10)); `key:c` -> (`key:c`, None).
pub fn turbo_split(spec: &str) -> (String, Option<u8>) {
    let rate = |rest: &str| rest.rsplit_once(':').map(|(base, n)| (base.to_string(), n.parse::<u8>().ok()));
    if let Some((base, n)) = spec.strip_prefix("turbo:").and_then(rate) {
        return (format!("mouse:{base}"), n);
    }
    if let Some((base, n)) = spec.strip_prefix("turbo-key:").and_then(rate) {
        return (format!("key:{base}"), n);
    }
    (spec.to_string(), None)
}

/// Inverse of [`turbo_split`]: add a repeat rate to a mouse or key assignment.
pub fn with_turbo(base: &str, rate: Option<u8>) -> String {
    let Some(n) = rate else { return base.to_string() };
    let n = n.clamp(TURBO_MIN, TURBO_MAX);
    if let Some(b) = base.strip_prefix("mouse:") {
        format!("turbo:{b}:{n}")
    } else if let Some(k) = base.strip_prefix("key:") {
        format!("turbo-key:{k}:{n}")
    } else {
        base.to_string()
    }
}

/// (label, spec) choices inside a category.
pub fn options_for(cat: usize, stages: usize) -> Vec<(String, String)> {
    match cat {
        CAT_MOUSE => {
            let mut v: Vec<(String, String)> = CLICK_CODES.iter().map(|(n, _)| (pretty_button(n), format!("mouse:{n}"))).collect();
            v.push(("Double click".to_string(), "double-click".to_string()));
            v
        }
        CAT_SYSTEM => {
            let mut v: Vec<(String, String)> =
                [("Sleep", "sleep"), ("Power", "power"), ("Wake", "wake")].iter().map(|(l, s)| (l.to_string(), format!("system:{s}"))).collect();
            v.push(("Profile cycle up".to_string(), "profile-cycle-up".to_string()));
            v.push(("Profile cycle down".to_string(), "profile-cycle-down".to_string()));
            v
        }
        3 => {
            let mut v = vec![
                ("Cycle stages".to_string(), "dpi-cycle".to_string()),
                ("Cycle up".to_string(), "dpi-up".to_string()),
                ("Cycle down".to_string(), "dpi-down".to_string()),
            ];
            for i in 1..=stages.clamp(1, 5) {
                v.push((format!("Stage {i}"), format!("dpi-stage:{i}")));
            }
            v.push(("Clutch 400 DPI".to_string(), "clutch:400".to_string()));
            v.push(("Clutch 800 DPI".to_string(), "clutch:800".to_string()));
            v
        }
        4 => [
            ("Play / Pause", "play-pause"),
            ("Mute", "mute"),
            ("Volume up", "vol-up"),
            ("Volume down", "vol-down"),
            ("Next track", "next"),
            ("Previous track", "prev"),
            ("Stop", "stop"),
        ]
        .iter()
        .map(|(l, s)| (l.to_string(), format!("media:{s}")))
        .collect(),
        _ => Vec::new(),
    }
}

fn pretty_button(name: &str) -> String {
    match name {
        "left" => "Left click",
        "right" => "Right click",
        "middle" => "Middle click",
        "back" => "Back",
        "forward" => "Forward",
        "scroll-up" => "Scroll up",
        "scroll-down" => "Scroll down",
        "dpi" => "DPI button",
        "right-front" => "Right front side button",
        "right-rear" => "Right rear side button",
        "dpi-up" => "DPI up",
        "dpi-down" => "DPI down",
        "tilt-left" => "Wheel tilt left",
        "tilt-right" => "Wheel tilt right",
        "clutch" => "Sensitivity clutch",
        "profile" => "Profile button",
        "scroll-mode" => "Scroll mode button",
        other => other,
    }
    .to_string()
}

/// What a button does out of the box on the mouse whose buttons these are: a click is
/// itself, anything else is named after the function the table has for it.
fn default_label(own: &str, buttons: &[PhysicalButton], macros_: &[MacroConfig]) -> String {
    let Some(b) = buttons.iter().find(|b| b.name == own).filter(|_| crate::device::button_code(own).is_none()) else {
        return pretty_button(own);
    };
    match (crate::config::spec_for(&b.default), b.default.0) {
        (Some(spec), _) => pretty_spec(Some(&spec), own, buttons, macros_),
        // Functions the config has no value for (the Basilisk V3's scroll-mode button and tilts).
        (None, [0x12, ..]) => "Scroll mode".into(),
        (None, [0x0e, _, 0x68, ..]) => "Scroll left".into(),
        (None, [0x0e, _, 0x69, ..]) => "Scroll right".into(),
        (None, _) => pretty_button(own),
    }
}

/// Human description of an assignment for the button list.
pub fn pretty_spec(spec: Option<&str>, own: &str, buttons: &[PhysicalButton], macros_: &[MacroConfig]) -> String {
    if let Some(s) = spec {
        let (base, rate) = turbo_split(s);
        if let Some(n) = rate {
            return format!("{} · turbo {n}/s", pretty_spec(Some(&base), own, buttons, macros_));
        }
        match software_step(spec, macros_) {
            Some(("launch", p)) => return format!("Program: {}", macros::launch_label(&p)),
            Some(("text", t)) => return format!("Text: {t}"),
            _ => {}
        }
        if let Some((id, play)) = parse_button(s).ok().flatten().and_then(|f| f.macro_binding()) {
            let name = macros_.iter().find(|m| m.id == id).map(|m| m.name.clone()).unwrap_or_else(|| format!("macro {id}"));
            return format!("Macro: {name} ({})", play.label().to_lowercase());
        }
    }
    match spec {
        None | Some("default") => format!("{} (default)", default_label(own, buttons, macros_)),
        Some("disabled") => "Disabled".into(),
        Some("hypershift") => "Hypershift".into(),
        Some("double-click") => "Double click".into(),
        Some("system:sleep") => "Sleep".into(),
        Some("system:power") => "Power".into(),
        Some("system:wake") => "Wake".into(),
        Some("dpi-cycle") => "DPI cycle".into(),
        Some("dpi-up") => "DPI cycle up".into(),
        Some("dpi-down") => "DPI cycle down".into(),
        Some(s) if s.starts_with("dpi-stage:") => format!("DPI stage {}", &s[10..]),
        Some(s) if s.starts_with("clutch:") => format!("Sensitivity clutch {} DPI", s[7..].replace(':', " x ")),
        Some("profile-next") => "Next profile".into(),
        Some("profile-prev") => "Previous profile".into(),
        Some("profile-cycle-up") => "Profile cycle up".into(),
        Some("profile-cycle-down") => "Profile cycle down".into(),
        Some(s) if s.starts_with("mouse:") => pretty_button(&s[6..]),
        Some(s) if s.starts_with("media:") => options_for(4, 1).iter().find(|(_, v)| v == s).map(|(l, _)| l.clone()).unwrap_or_else(|| s.to_string()),
        Some("key:") => "Keyboard: type a key".into(),
        Some(s) if s.starts_with("key:") => {
            let parts: Vec<String> = s[4..]
                .split('+')
                .map(|p| {
                    let p = p.trim();
                    if p.len() == 1 {
                        p.to_uppercase()
                    } else {
                        let mut c = p.chars();
                        c.next().map(|x| x.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
                    }
                })
                .collect();
            format!("Key: {}", parts.join(" + "))
        }
        Some(s) => s.to_string(),
    }
}

fn customize(ui: &Ui, f: &mut Form) {
    let cfg = &ui.cfg;
    f.close_card();
    let base_layers = ui.spec.button_layers().len();
    let mut layers = vec!["Normal".to_string()];
    if base_layers == 2 {
        layers.push("Hypershift".into());
    }
    layers.extend(cfg.games.iter().map(|g| {
        let l = g.label();
        if l.chars().count() > 20 { format!("{}...", l.chars().take(18).collect::<String>().trim_end()) } else { l }
    }));
    let layer_sel = match ui.layer {
        Layer::Normal => 0,
        Layer::Hypershift => 1,
        Layer::Game(i) => base_layers + i.min(cfg.games.len().saturating_sub(1)),
    };
    if layers.len() > 1 {
        f.chips_wide("Layer", &layers, Some(layer_sel), Id::Layer);
    }
    let (origin, width, top) = (f.x, f.w, f.y);
    let buttons = ui.buttons();
    let sel = buttons.iter().position(|b| b.name == ui.sel().name).unwrap_or(0);
    let hs = ui.layer == Layer::Hypershift;
    let layer_buttons = ui.layer_buttons();
    let list_w = width * 23 / 100;
    let editor_w = width * 44 / 100;
    f.w = list_w;
    f.section("Bindings");
    for (i, button) in buttons.iter().enumerate() {
        let name = button.name;
        let key = if hs { format!("hypershift.{name}") } else { name.into() };
        let binding = layer_buttons.get(&key);
        let inherited = matches!(ui.layer, Layer::Game(_)) && binding.is_none();
        let spec = binding.or_else(|| if inherited { cfg.buttons.get(name) } else { None });
        let mut sub = pretty_spec(spec.map(String::as_str), name, buttons, &cfg.macros);
        if inherited {
            sub.push_str(" / Normal");
        }
        f.push(Id::SelectButton(i), f.x + PAD, f.y, f.w - 2 * PAD, 43, Kind::Row { title: pretty_button(name), sub, selected: i == sel });
        f.y += 44;
    }
    f.close_card();
    let list_bottom = f.y;
    f.x = origin + list_w;
    f.w = editor_w;
    f.y = top;
    f.section(&pretty_button(ui.sel().name));
    if hs && !cfg.buttons.values().any(|v| v == "hypershift") {
        f.gap(6);
        f.note("No button is assigned to Hypershift yet, so this layer cannot be reached. Assign Hypershift to a button in the normal layer first.");
    }
    if let Layer::Game(i) = ui.layer {
        f.gap(6);
        let exe = cfg.games.get(i).map(|g| g.label()).unwrap_or_else(|| "?".into());
        f.note(&format!("Layout used while {exe} is in the foreground: the tray app writes it to the mouse when the game starts and restores the Normal layout when it ends. Buttons set to Default keep their Normal assignment."));
    }

    let name = ui.sel().name;
    let key = ui.button_key();
    let spec = layer_buttons.get(&key).map(String::as_str);
    let cat = if ui.key_mode.as_deref() == Some(key.as_str()) {
        CAT_KEYBOARD
    } else if ui.text_mode.as_deref() == Some(key.as_str()) {
        CAT_TEXT
    } else {
        category_of(spec, &cfg.macros)
    };
    let (base, rate) = spec.map(turbo_split).unwrap_or((String::new(), None));
    let cats = CATEGORIES.map(String::from);
    f.chips_wide("", if base_layers == 1 { &cats[..CAT_HYPERSHIFT] } else { &cats }, Some(cat), Id::Category(0));
    match cat {
        CAT_MOUSE | 3 | 4 | CAT_SYSTEM => {
            let opts = options_for(cat, cfg.dpi.stages.len());
            let labels: Vec<String> = opts.iter().map(|(l, _)| l.clone()).collect();
            let sel = opts.iter().position(|(_, s)| *s == base);
            f.chips_wide("", &labels, sel, Id::Option(0));
            if cat == CAT_MOUSE && base.starts_with("mouse:") {
                turbo_controls(f, rate);
            }
            if cat == CAT_SYSTEM {
                f.note("Sleep, Power and Wake send the system's power keys, like the keys on some keyboards. Windows decides what happens (sleep, shut down, wake).");
            }
        }
        CAT_KEYBOARD => {
            let cur = base.strip_prefix("key:").unwrap_or("");
            f.edit("Key combination", "", cur, false, Id::KeyEdit);
            f.buttons(&[(if ui.shortcut.is_some() { "Press keys (Esc cancels)" } else { "Record shortcut" }, Id::CaptureShortcut, false)]);
            if base.starts_with("key:") {
                turbo_controls(f, rate);
            }
        }
        CAT_MACRO => {
            let bound = spec.and_then(|s| parse_button(s).ok().flatten()).and_then(|f| f.macro_binding());
            let names: Vec<String> = cfg.macros.iter().map(|m| m.name.clone()).collect();
            let sel = bound.and_then(|(id, _)| cfg.macros.iter().position(|m| m.id == id));
            f.chips_wide("Macro", &names, sel, Id::Option(0));
            let play = bound.map(|(_, p)| p).unwrap_or(Playback::Times(1));
            f.chips_wide("Playback", &PLAYBACKS.map(String::from), Some(playback_index(play)), Id::MacroPlay);
            if let Playback::Times(n) = play {
                if n > 1 {
                    f.slider("Repeat count", "", 2, macros::TIMES_MAX as i32, 1, n as i32, |v| format!("{v} x"), Id::MacroTimes);
                }
            }
            if ui.macro_onboard == Some(true) {
                f.note("Plays from mouse memory.");
            } else {
                f.note("Keep the tray running for macro playback.");
            }
        }
        CAT_LAUNCH => {
            match software_step(spec, &cfg.macros) {
                Some((_, p)) => f.note(&format!("Starts {p} when the button is pressed. Click Program again to choose another one.")),
                None => f.note("Choose the program in the dialog. The button then starts it, or opens the file, when pressed."),
            }
            f.note("The tray app does the starting (the mouse sends one of the keys F13 to F24, which the tray turns into the launch), so keep it running. Windows shortcuts need no program: assign them as Keyboard keys, e.g. win+d.");
        }
        CAT_TEXT => {
            let cur = software_step(spec, &cfg.macros).filter(|(k, _)| *k == "text").map(|(_, t)| t).unwrap_or_default();
            f.edit("Text to type", "", &cur, false, Id::TextEdit);
            f.note("The tray app types the text when the button is pressed, as Unicode characters, so any keyboard layout and any character work. Keep the tray running.");
        }
        CAT_HYPERSHIFT => f.note("While this button is held, the Hypershift layer is active: all other buttons use their Hypershift assignment."),
        CAT_DISABLED => f.note("The button does nothing."),
        _ => f.note(&default_label(name, buttons, &cfg.macros)),
    }

    f.close_card();
    let art_h = ((ui.view_h() as f32 / ui.scale) as i32 - f.y - 16).clamp(100, 160);
    let regions = mouse_regions(f, f.x, f.y, f.w, art_h, buttons);
    f.push(Id::SelectButton(sel), f.x, f.y, f.w, art_h, Kind::MouseArt { highlight: sel, regions });
    let editor_bottom = f.y + art_h;
    f.x = origin + list_w + editor_w;
    f.w = width - list_w - editor_w;
    f.y = top;
    macros_section(ui, f);
    f.close_card();
    f.y = f.y.max(list_bottom).max(editor_bottom);
    f.x = origin;
    f.w = width;
}

/// The macro list with the recorder.
fn macros_section(ui: &Ui, f: &mut Form) {
    let cfg = &ui.cfg;
    f.section_icon("Macros", Some(Icon::Keyboard));
    if ui.is_recording() {
        f.note(&format!(
            "Recording for {} s: {} events so far. Press keys and mouse buttons (the delays between them are recorded too), then click Stop or press Esc.",
            ui.rec_secs, ui.rec_count
        ));
        f.buttons(&[("Stop recording", Id::MacroStop, true)]);
        return;
    }
    f.buttons(&[("Record new", Id::MacroNew, true)]);
    let n = cfg.macros.len();
    if n == 0 {
        f.note("No macros recorded.");
    } else {
        let i = ui.sel_macro.unwrap_or(0).min(n - 1);
        let m = &cfg.macros[i];
        if n > 1 {
            f.buttons(&[("Previous", Id::SelectMacro((i + n - 1) % n), false), ("Next", Id::SelectMacro((i + 1) % n), false)]);
        }
        f.edit("Name", "", &m.name, false, Id::MacroName);
        f.note(&format!("{} / {}   ·   {} events", i + 1, n, m.events.len()));
        f.note(&m.events.join(", "));
        f.buttons(&[("Record again", Id::MacroRecord, false), ("Delete", Id::MacroDelete, false)]);
    }
    if let Some(st) = ui.macro_storage
        && ui.macro_onboard == Some(true)
    {
        f.note(&format!("{} / {} bytes free", st.available, st.total));
    }
}

/// Turbo toggle and rate slider under a mouse or keyboard assignment.
fn turbo_controls(f: &mut Form, rate: Option<u8>) {
    f.toggle("Turbo", "Repeat while held", rate.is_some(), Id::Turbo);
    if let Some(n) = rate {
        f.slider("Repeat rate", "", TURBO_MIN as i32, TURBO_MAX as i32, 1, n as i32, |v| format!("{v} / s"), Id::TurboRate);
    }
}

fn app(ui: &Ui, f: &mut Form) {
    let cfg = &ui.cfg;
    f.section_icon("Tray app", Some(Icon::Program));
    f.toggle("Start at login", "Run in the tray when Windows starts", ui.autostart, Id::Autostart);
    if ui.autostart {
        f.toggle("Open Settings at login", "Show the window instead of starting in the tray only", cfg.tray.show_settings_at_login, Id::StartupWindow);
    }
    if ui.spec.battery {
        f.slider(
            "Battery refresh",
            "How often the tray icon reads the battery while you use the mouse",
            10,
            300,
            10,
            cfg.tray.poll_seconds as i32,
            |v| format!("{v} s"),
            Id::PollSeconds,
        );
    }
    f.gap(4);
    f.buttons(&[
        ("Open config file", Id::OpenConfig, false),
        ("Re-import from mouse", Id::Reimport, false),
        ("Re-apply everything", Id::Reapply, false),
        ("Refresh", Id::Refresh, false),
    ]);
    f.note("Re-import reads from the mouse. Re-apply sends saved settings to it.");

    f.section_icon("Onboard profile", Some(Icon::Layers));
    let (stored, max) = ui.profiles.unwrap_or((1, 1));
    if max <= 1 {
        f.info("Hardware slots", if ui.profiles.is_some() { "1   /   Use Profiles for more layouts" } else { "Not reported" });
    } else {
        let slots: Vec<String> = (1..=max.clamp(1, 5)).map(|n| n.to_string()).collect();
        f.chips("Profile in use", "Stored on the mouse", &slots, Some((cfg.profile.active as usize).clamp(1, slots.len()) - 1), Id::Profile);
        f.note(&format!("The mouse holds {stored} of {max} profiles. Selecting an empty slot creates it and writes this config to it."));
    }

    if ui.wireless && ui.spec.pairing {
        f.section_icon("Dongle pairing", Some(Icon::Link));
        match &ui.paired {
            Some(list) if !list.is_empty() => {
                for d in list {
                    let state = match d.status {
                        0 => "not connected",
                        1 => "connected",
                        _ => "state unknown",
                    };
                    f.info("Paired device", &format!("product id 0x{:04x}  ·  {state}", d.product_id));
                }
            }
            Some(_) => f.info("Paired device", "none reported"),
            None => f.info("Paired device", "-"),
        }
        if ui.pairing_since.is_some() {
            f.note("Pairing mode is on: switch the mouse off and on (or plug the dongle in next to it). A newly paired mouse shows up above.");
            f.buttons(&[("Cancel pairing", Id::PairCancel, true)]);
        } else {
            f.buttons(&[("Pair a device", Id::PairStart, true), (if ui.confirm_unpair { "Yes, unpair" } else { "Unpair this mouse" }, Id::Unpair, false)]);
        }
        if let Some(on) = ui.auto_pair {
            f.toggle("Auto-pairing", "Let the dongle pair with a compatible mouse by itself", on, Id::AutoPair);
        }
        f.note("Same commands as Synapse's device pairing. Unpairing makes the dongle forget the mouse; it stops working until paired again, so use it only to move the mouse to another dongle.");
    }

    f.section_icon("Device", Some(Icon::Info));
    let model = ui.spec.name.split(" (").next().unwrap_or(&ui.spec.name);
    let link = if ui.wireless { "via its wireless dongle" } else { "wired" };
    let trust = if ui.spec.verified {
        ""
    } else if ui.cfg.device.allow_unverified.allows(ui.spec.product_id) {
        "  ·  unverified, writes allowed on the Devices page"
    } else {
        "  ·  unverified: read-only until writes are allowed on the Devices page"
    };
    if ui.spec.is_placeholder() {
        f.info("Mouse", "none opened yet");
    } else {
        f.info("Mouse", &format!("{model}, {link} (product id 0x{:04x}){trust}", ui.spec.product_id));
    }
    f.info("Mouse firmware", &ui.fw.map(|(a, b)| format!("{a}.{b}")).unwrap_or_else(|| "-".into()));
    if ui.wireless {
        f.info("Dongle firmware", &ui.dongle_fw.map(|(a, b)| format!("{a}.{b}")).unwrap_or_else(|| "-".into()));
    }
    f.info("Serial", ui.serial.as_deref().unwrap_or("-"));
    f.info("Config file", &crate::config_path().to_string_lossy());
    f.info(
        "State",
        if ui.pending {
            "changes pending (mouse asleep)"
        } else if ui.asleep {
            "mouse asleep"
        } else if ui.connected {
            "connected"
        } else {
            "not connected"
        },
    );
    f.section_icon("About", Some(Icon::Help));
    f.info(crate::NAME, crate::VERSION);
    f.info("Maintainer", crate::MAINTAINER);
    if crate::update::repository().is_some() {
        f.link("Project", "GitHub", env!("CARGO_PKG_REPOSITORY"), "");
    }
}

/// Rows an owner has partly tested (reads and some writes), short of verified.
const TESTING: &[u16] = &[0x00B6];

/// How far razerrust goes with one row of the device table.
fn device_status(d: &DeviceSpec) -> Status {
    if d.verified {
        Status::Verified
    } else if TESTING.contains(&d.product_id) {
        Status::Testing
    } else {
        Status::ReadOnly
    }
}

/// One line per model and status: wired and wireless rows of the same mouse
/// share a line when they have the same status. (model, rows)
fn device_models(st: Status) -> Vec<(&'static str, Vec<&'static DeviceSpec>)> {
    let mut out: Vec<(&'static str, Vec<&'static DeviceSpec>)> = Vec::new();
    for d in crate::device::DEVICES.iter().filter(|d| device_status(d) == st) {
        let name: &'static str = match &d.name {
            std::borrow::Cow::Borrowed(s) => s,
            std::borrow::Cow::Owned(_) => continue,
        };
        let model = name.split(" (").next().unwrap_or(name).trim_start_matches("Razer ");
        match out.iter_mut().find(|(m, _)| *m == model) {
            Some((_, rows)) => rows.push(d),
            None => out.push((model, vec![d])),
        }
    }
    out
}

/// "0x00C0 wired, 0x00C1 wireless  ·  35000 DPI  ·  125-8000 Hz  ·  7 buttons"
fn device_note(rows: &[&DeviceSpec]) -> String {
    let ids: Vec<String> = rows.iter().map(|d| format!("0x{:04X} {}", d.product_id, if d.wireless { "wireless" } else { "wired" })).collect();
    let dpi = rows.iter().map(|d| d.dpi_max).max().unwrap_or(0);
    let hz = rows.iter().flat_map(|d| d.polling_rates.iter().copied()).max().unwrap_or(1000);
    let mut parts = vec![ids.join(", "), format!("{dpi} DPI"), format!("125-{hz} Hz")];
    if device_status(rows[0]) != Status::ReadOnly {
        parts.push(format!("{} buttons", rows[0].buttons.len()));
    }
    if !rows[0].lighting.is_empty() {
        parts.push("lighting".into());
    }
    if !rows.iter().any(|d| d.battery) {
        parts.push("no battery".into());
    }
    parts.join("  \u{b7}  ")
}

/// The device table: verified, being tested, and known but read-only.
fn devices(ui: &Ui, f: &mut Form) {
    let here = |rows: &[&DeviceSpec]| ui.connected && rows.iter().any(|d| d.product_id == ui.spec.product_id);

    f.section_icon("Connected", Some(Icon::Mouse));
    if ui.connected {
        let model = ui.spec.name.split(" (").next().unwrap_or(&ui.spec.name);
        let allowed = ui.cfg.device.allow_unverified.allows(ui.spec.product_id);
        let state = match (ui.spec.verified, allowed) {
            (true, _) => "verified, every setting is written",
            (false, true) => "not verified: writes allowed by you, for testing",
            (false, false) => "not verified: read-only",
        };
        f.info("Mouse", &format!("{model} (product id 0x{:04x})  \u{b7}  {state}", ui.spec.product_id));
    } else {
        f.info("Mouse", "none connected");
    }
    // The owner's opt-in, per product id ([device] allow_unverified in the config file).
    if !ui.spec.verified && !ui.spec.is_placeholder() {
        let allowed = ui.cfg.device.allow_unverified.allows(ui.spec.product_id);
        let sub = if allowed {
            "On: changes you make here, in the tray and with the CLI are written to this mouse"
        } else {
            "Off: razerrust only reads this mouse. Switch on to test writes on it, at your own risk"
        };
        f.toggle("Allow writes to this mouse", sub, allowed, Id::AllowUnverified);
        f.note("Permission applies only to this model.");
    }

    let groups: [(&str, Icon, Status, &str); 3] = [
        ("Verified", Icon::Check, Status::Verified, "Tested write by write on the mouse and read back. razerrust writes to these without asking."),
        (
            "Being tested",
            Icon::Warning,
            Status::Testing,
            "An owner has read back part of the settings. Writes need the owner's opt-in: the switch above with the mouse connected.",
        ),
        (
            "Read-only",
            Icon::Info,
            Status::ReadOnly,
            "Product id, polling command and DPI ceiling are known; status and probe work, every write is refused until its owner allows them with the switch above to test the mouse.",
        ),
    ];
    for (title, icon, st, text) in groups {
        let rows = device_models(st);
        if rows.is_empty() {
            continue;
        }
        f.section_icon(title, Some(icon));
        f.note(text);
        for (model, specs) in &rows {
            let mut note = device_note(specs);
            if here(specs) {
                note.push_str("  \u{b7}  connected");
            }
            f.status(st, model, &note);
        }
    }

    f.section_icon("Any other Razer mouse", Some(Icon::Help));
    f.note("Unlisted mice with a compatible HID interface open read-only. Use razerrust probe to inspect one.");
}

fn capabilities(ui: &Ui, f: &mut Form) {
    f.section_icon("Detected mouse", Some(Icon::Mouse));
    if ui.connected && ui.spec.is_known() {
        let d = &ui.spec;
        f.info("Model", d.name.as_ref());
        f.info("DPI ceiling", &format!("{} DPI", d.dpi_max));
        f.info("Polling rates", &format!("{} Hz", d.rates_text()));
        f.info("Assignable inputs", &d.buttons.len().to_string());
        let zones: Vec<_> = d.lighting.iter().map(|(name, _)| *name).collect();
        f.info("Lighting zones", if zones.is_empty() { "None listed".into() } else { zones.join(", ") }.as_str());
        f.info("Button layers", if d.button_layers().len() > 1 { "Normal and Hypershift" } else { "Normal" });
    } else {
        f.note(if ui.connected { "This model has no confirmed capability table." } else { "Connect a mouse to see its capabilities." });
    }
    f.section_icon("On this PC", Some(Icon::Layers));
    f.info("Layouts", "Profiles");
    f.info("Automatic switching", "Games");
    f.info(
        "Macro playback",
        match ui.macro_onboard {
            Some(true) => "Onboard or tray",
            Some(false) => "Tray",
            None => "Not reported",
        },
    );
}

// Mouse illustration (top view) with clickable button areas.

/// Geometry of the drawing in logical units relative to the art box.
struct MouseGeom {
    cx: i32,
    top: i32,
    w: i32,
    h: i32,
}

fn geom(x: i32, y: i32, w: i32, h: i32) -> MouseGeom {
    let mh = (h - 16).min(200);
    let mw = (mh * 62 / 100).min(w - 24);
    MouseGeom { cx: x + w / 2, top: y + (h - mh) / 2, w: mw, h: mh }
}

/// Clickable regions (button index → scaled rect), computed with the same geometry as the drawing.
fn mouse_regions(f: &Form, x: i32, y: i32, w: i32, h: i32, buttons: &[crate::device::PhysicalButton]) -> Vec<(usize, RECT)> {
    let g = geom(x, y, w, h);
    let s = |v: i32| f.s(v);
    let l = g.cx - g.w / 2;
    let split = g.top + g.h * 42 / 100;
    let wheel_w = g.w / 6;
    let wheel_h = g.h / 7;
    let wheel_y = g.top + g.h * 12 / 100;
    let r = |x: i32, y: i32, w: i32, h: i32| RECT { left: s(x), top: s(y), right: s(x + w), bottom: s(y + h) };
    let mut v: Vec<(usize, RECT)> = extra_shapes(&g, buttons)
        .into_iter()
        .filter_map(|(name, (ex, ey, ew, eh))| buttons.iter().position(|b| b.name == name).map(|i| (i, r(ex, ey, ew, eh))))
        .collect();
    v.push((2, r(g.cx - wheel_w / 2, wheel_y, wheel_w, wheel_h)));
    for (i, fraction) in [(3, 48), (4, 34)] {
        v.push((i, r(l - 3, g.top + g.h * fraction / 100, 9, g.h * 12 / 100)));
    }
    // The wheel's two directions, on the mice that let them be assigned.
    let (up, down) = wheel_buttons(buttons);
    v.extend(up.map(|i| (i, r(g.cx - wheel_w / 2 - 4, wheel_y - 18, wheel_w + 8, 18))));
    v.extend(down.map(|i| (i, r(g.cx - wheel_w / 2 - 4, wheel_y + wheel_h, wheel_w + 8, 18))));
    v.extend([(0, r(l, g.top, g.w / 2, split - g.top)), (1, r(g.cx, g.top, g.w / 2, split - g.top))]);
    v
}

/// The indices of scroll up and scroll down in a mouse's button list, when it has them.
fn wheel_buttons(buttons: &[crate::device::PhysicalButton]) -> (Option<usize>, Option<usize>) {
    let at = |name: &str| buttons.iter().position(|b| b.name == name);
    (at("scroll-up"), at("scroll-down"))
}

/// Where the buttons beyond the seven clicks sit on the drawing, in unscaled
/// coordinates: the DPI button (or the Basilisk's DPI up and down) behind the
/// wheel, the tilts on either side of it, the clutch on the side below the
/// side buttons. On some mice (the Viper V3 Pro) the DPI button is really
/// underneath; the drawing puts it where a hand would look for it.
/// (x, y, w, h)
type Area = (i32, i32, i32, i32);

fn extra_shapes(g: &MouseGeom, buttons: &[crate::device::PhysicalButton]) -> Vec<(&'static str, Area)> {
    // A scroll-mode button sits right behind the wheel and pushes the DPI button back.
    let dpi_at = if buttons.iter().any(|b| b.name == "scroll-mode") { 37 } else { 32 };
    let l = g.cx - g.w / 2;
    let wheel_w = g.w / 6;
    let wheel_h = g.h / 7;
    let wheel_y = g.top + g.h * 12 / 100;
    let dpi_w = wheel_w - 6;
    let dpi_h = g.h * 4 / 100;
    vec![
        ("tilt-left", (g.cx - wheel_w / 2 - 14, wheel_y + wheel_h / 4, 10, wheel_h / 2)),
        ("tilt-right", (g.cx + wheel_w / 2 + 4, wheel_y + wheel_h / 4, 10, wheel_h / 2)),
        ("scroll-mode", (g.cx - dpi_w / 2, g.top + g.h * 32 / 100, dpi_w, dpi_h)),
        ("dpi", (g.cx - dpi_w / 2, g.top + g.h * dpi_at / 100, dpi_w, dpi_h)),
        ("dpi-up", (g.cx - dpi_w / 2, g.top + g.h * 32 / 100, dpi_w, dpi_h)),
        ("dpi-down", (g.cx - dpi_w / 2, g.top + g.h * 37 / 100, dpi_w, dpi_h)),
        ("clutch", (l - 12, g.top + g.h * 62 / 100, 16, g.h * 8 / 100)),
        // The right flank of a symmetrical mouse: the mirror image of the two left side buttons.
        ("right-front", (g.cx + g.w / 2 - 6, g.top + g.h * 34 / 100, 16, g.h * 12 / 100)),
        ("right-rear", (g.cx + g.w / 2 - 6, g.top + g.h * 48 / 100, 16, g.h * 12 / 100)),
    ]
}

#[path = "plate.rs"]
mod plate;
pub use plate::draw_mouse;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::{BASILISK_V2_BUTTONS, BASILISK_V3_BUTTONS, BUTTONS};

    #[test]
    fn a_default_is_named_after_the_mouse_that_has_the_button() {
        let label = |own: &str, buttons: &[PhysicalButton]| pretty_spec(None, own, buttons, &[]);
        assert_eq!(label("left", BUTTONS), "Left click (default)");
        assert_eq!(label("dpi", BUTTONS), "DPI cycle (default)");
        // The Basilisk V3: functions without a config value still get one name.
        assert_eq!(label("dpi", BASILISK_V3_BUTTONS), "DPI cycle (default)");
        assert_eq!(label("scroll-mode", BASILISK_V3_BUTTONS), "Scroll mode (default)");
        assert_eq!(label("tilt-left", BASILISK_V3_BUTTONS), "Scroll left (default)");
        assert_eq!(label("tilt-right", BASILISK_V3_BUTTONS), "Scroll right (default)");
        assert_eq!(label("clutch", BASILISK_V3_BUTTONS), "Sensitivity clutch 400 DPI (default)");
        assert_eq!(label("clutch", BASILISK_V2_BUTTONS), "Sensitivity clutch 788 DPI (default)");
        assert_eq!(pretty_spec(Some("disabled"), "dpi", BASILISK_V3_BUTTONS, &[]), "Disabled");
    }
}
