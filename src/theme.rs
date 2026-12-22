//! Copyright (c) 2026 iK4w4. Licensed under the PolyForm Noncommercial License 1.0.0; see LICENSE.
//!
//! Design system: flat surfaces, one accent colour, Inter text, Phosphor
//! icons. No glass, glow, shadows or neumorphic depth: every card and
//! control is a flat fill with a 1 px border. Dark and light palettes share
//! the same geometry; only colour changes.
//!
//! Everything is laid out on a 4 px grid: every padding, gap and control
//! height below is a multiple of 4, so columns line up and card edges stay
//! flush at any window size and any DPI.

use egui::epaint::{RectShape, Shadow, Shape};
use egui::{
    Color32, FontData, FontDefinitions, FontFamily, FontId, Margin, Pos2, Rect, Response, RichText,
    Rounding, Sense, Stroke, Ui, Vec2,
};

// ------------------------------------------------------------------ grid
/// Base spacing unit. Every gap and padding is a multiple of this.
pub const G1: f32 = 4.0;
pub const G2: f32 = 8.0;
pub const G3: f32 = 12.0;
pub const G4: f32 = 16.0;
pub const G5: f32 = 20.0;
pub const G6: f32 = 24.0;

/// Corner radii, all on the grid.
pub const R_CTRL: f32 = 8.0;
pub const R_CARD: f32 = 12.0;

/// Fixed control heights, all multiples of 4.
pub const H_CTRL: f32 = 36.0;
pub const H_CTRL_SM: f32 = 32.0;
#[allow(dead_code)]
pub const H_ROW: f32 = 40.0;
pub const H_NAV: f32 = 40.0;
pub const H_APPLY: f32 = 56.0;
pub const H_CHIP: f32 = 28.0;
#[allow(dead_code)]
pub const H_PILL: f32 = 24.0;
pub const H_STATUS: f32 = 32.0;
pub const H_HEADER: f32 = 64.0;
pub const H_SWITCH: f32 = 24.0;
pub const W_SWITCH: f32 = 44.0;
pub const H_MODE_CARD: f32 = 176.0;
pub const H_PROGRESS: f32 = 8.0;

/// Card surface as one shape, so it can be reserved before content is laid
/// out and painted underneath it (equal-height columns).
pub fn card_shape(rect: Rect, p: &Palette) -> Shape {
    Shape::Rect(RectShape::new(
        rect,
        R_CARD,
        p.card,
        Stroke::new(1.0_f32, p.border),
    ))
}

/// Switch painted at an exact rect. `t` is the 0..1 animation position.
pub fn paint_switch(
    painter: &egui::Painter,
    rect: Rect,
    p: &Palette,
    t: f32,
    enabled: bool,
    focused: bool,
) {
    let on = t > 0.5;
    let track = if !enabled {
        p.inset
    } else if on {
        p.accent
    } else {
        p.inset
    };
    inset_surface(painter, rect, H_SWITCH * 0.5, p, track, p.border_strong);
    if on && enabled {
        painter.rect_filled(rect, H_SWITCH * 0.5, track);
    }
    focus_ring(painter, rect, H_SWITCH * 0.5, focused, p);
    let knob_r = 8.0;
    let knob_x = rect.left() + H_SWITCH * 0.5 + t * (W_SWITCH - H_SWITCH);
    let knob_color = if !enabled {
        p.faint
    } else if on {
        Color32::WHITE
    } else {
        p.dim
    };
    painter.circle_filled(Pos2::new(knob_x, rect.center().y), knob_r, knob_color);
}

/// Hand-painted slider: inset track, accent fill, raised knob. Click or drag
/// anywhere on the track to set the value; arrow keys step it when focused.
/// Returns true when the value changed.
pub fn slider(
    ui: &mut Ui,
    p: &Palette,
    _id: &str,
    value: &mut u32,
    lo: u32,
    hi: u32,
    enabled: bool,
) -> bool {
    let width = ui.available_width();
    let sense = if enabled {
        Sense::click_and_drag()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 24.0), sense);
    let knob_r = 8.0;
    let track = Rect::from_min_max(
        Pos2::new(rect.left() + knob_r, rect.center().y - 3.0),
        Pos2::new(rect.right() - knob_r, rect.center().y + 3.0),
    );
    let span = (hi.saturating_sub(lo)).max(1) as f32;
    let mut changed = false;

    if enabled {
        if let Some(pos) = resp.interact_pointer_pos() {
            if resp.dragged() || resp.clicked() {
                let f = ((pos.x - track.left()) / track.width().max(1.0)).clamp(0.0, 1.0);
                let new = lo + (f * span).round() as u32;
                if new != *value {
                    *value = new;
                    changed = true;
                }
            }
        }
        if resp.has_focus() {
            let step = if ui.input(|i| i.modifiers.shift) {
                10
            } else {
                1
            };
            if ui.input(|i| i.key_pressed(egui::Key::ArrowRight)) {
                let new = (*value).saturating_add(step).min(hi);
                if new != *value {
                    *value = new;
                    changed = true;
                }
            }
            if ui.input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
                let new = (*value).saturating_sub(step).max(lo);
                if new != *value {
                    *value = new;
                    changed = true;
                }
            }
        }
    }

    let painter = ui.painter();
    inset_surface(painter, track, 3.0, p, p.inset, p.inset_border);
    let frac = ((*value).clamp(lo, hi).saturating_sub(lo)) as f32 / span;
    if frac > 0.0 {
        let fill_w = (track.width() * frac).max(6.0).min(track.width());
        let fill = Rect::from_min_size(track.min, Vec2::new(fill_w, track.height()));
        painter.rect_filled(fill, 3.0, if enabled { p.accent } else { p.faint });
    }
    let knob_x = track.left() + track.width() * frac;
    let knob = Rect::from_center_size(
        Pos2::new(knob_x, rect.center().y),
        Vec2::splat(knob_r * 2.0),
    );
    if enabled {
        painter.circle_filled(
            knob.center(),
            knob_r,
            if resp.hovered() || resp.dragged() {
                p.text
            } else {
                p.dim
            },
        );
        painter.circle_stroke(knob.center(), knob_r, Stroke::new(1.0_f32, p.border_strong));
    } else {
        painter.circle_filled(knob.center(), knob_r, p.inset);
    }
    focus_ring(painter, knob, knob_r, resp.has_focus(), p);
    if enabled && resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    changed
}

/// Card and inset padding, equal on all four sides.
pub const PAD_CARD: f32 = 20.0;
pub const PAD_INSET: f32 = 12.0;

/// Sidebar width and the reserved scrollbar gutter.
pub const SIDEBAR_W: f32 = 208.0;
pub const SCROLL_GUTTER: f32 = 16.0;

/// Dashboard card geometry, all on the 4 px grid.
pub const H_STAT_CARD: f32 = 104.0;
pub const H_GRAPH_CARD: f32 = 252.0;
/// Verified-values table row height; card heights snap to whole rows.
pub const H_TABLE_ROW: f32 = 24.0;
/// Rows shown before the expand toggle; keeps graph and table one height.
pub const TABLE_ROWS_SHOWN: usize = 5;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ThemeKind {
    Dark,
    Light,
}

impl ThemeKind {
    pub fn label(self) -> &'static str {
        match self {
            ThemeKind::Dark => "dark",
            ThemeKind::Light => "light",
        }
    }
    pub fn from_label(s: &str) -> ThemeKind {
        if s == "light" {
            ThemeKind::Light
        } else {
            ThemeKind::Dark
        }
    }
}

/// Colour tokens. Every fill is opaque and flat.
#[derive(Clone, Copy)]
pub struct Palette {
    pub kind: ThemeKind,
    pub base: Color32,
    /// Same as `base`; kept for contrast checks.
    pub base_solid: Color32,
    pub sidebar: Color32,
    pub card: Color32,
    pub inset: Color32,
    pub raised: Color32,
    pub hover: Color32,
    pub pressed: Color32,
    pub border: Color32,
    pub border_strong: Color32,
    pub inset_border: Color32,
    pub text: Color32,
    pub dim: Color32,
    pub faint: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub accent_pressed: Color32,
    pub accent_text: Color32,
    pub accent_ring: Color32,
    pub on_accent: Color32,
    pub selected_bg: Color32,
    pub success: Color32,
    pub warning: Color32,
    pub danger: Color32,
    pub scroll_handle: Color32,
    pub scroll_handle_hover: Color32,
    /// Always true: flat design is opaque.
    pub opaque: bool,
}

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// Palette for a theme. Flat and opaque.
///
/// Every text colour below is checked against its grounds by the
/// `text_tokens_meet_wcag_aa` test: 4.5:1 minimum on card, base and inset.
pub fn palette(kind: ThemeKind) -> Palette {
    match kind {
        ThemeKind::Dark => Palette {
            kind,
            base: rgb(10, 14, 19),
            base_solid: rgb(10, 14, 19),
            sidebar: rgb(13, 18, 24),
            card: rgb(19, 25, 32),
            inset: rgb(13, 18, 24),
            raised: rgb(24, 31, 40),
            hover: rgb(28, 37, 48),
            pressed: rgb(16, 22, 29),
            border: rgb(35, 44, 54),
            border_strong: rgb(48, 60, 72),
            inset_border: rgb(35, 44, 54),
            text: rgb(238, 244, 248),
            dim: rgb(164, 178, 190),
            faint: rgb(145, 160, 174),
            accent: rgb(41, 182, 232),
            accent_hover: rgb(72, 196, 240),
            accent_pressed: rgb(24, 158, 208),
            accent_text: rgb(94, 205, 245),
            accent_ring: rgb(41, 182, 232),
            on_accent: rgb(4, 26, 40),
            selected_bg: rgb(18, 42, 56),
            success: rgb(74, 222, 158),
            warning: rgb(250, 204, 21),
            danger: rgb(248, 113, 113),
            scroll_handle: rgb(42, 54, 66),
            scroll_handle_hover: rgb(58, 74, 90),
            opaque: true,
        },
        ThemeKind::Light => Palette {
            kind,
            base: rgb(242, 245, 247),
            base_solid: rgb(242, 245, 247),
            sidebar: rgb(233, 238, 242),
            card: rgb(255, 255, 255),
            inset: rgb(233, 238, 242),
            raised: rgb(255, 255, 255),
            hover: rgb(238, 243, 247),
            pressed: rgb(222, 231, 238),
            border: rgb(214, 221, 227),
            border_strong: rgb(188, 199, 208),
            inset_border: rgb(214, 221, 227),
            text: rgb(18, 28, 38),
            dim: rgb(62, 80, 94),
            faint: rgb(78, 96, 110),
            accent: rgb(0, 110, 175),
            accent_hover: rgb(0, 116, 186),
            accent_pressed: rgb(0, 94, 152),
            accent_text: rgb(0, 92, 155),
            accent_ring: rgb(0, 140, 205),
            on_accent: rgb(255, 255, 255),
            selected_bg: rgb(214, 235, 247),
            success: rgb(6, 95, 58),
            warning: rgb(133, 84, 0),
            danger: rgb(178, 34, 34),
            scroll_handle: rgb(188, 199, 208),
            scroll_handle_hover: rgb(160, 175, 188),
            opaque: true,
        },
    }
}

// ------------------------------------------------------------------ fonts
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum F {
    Reg,
    Med,
    Sb,
    Mono,
}

pub fn font_id(kind: F, size: f32) -> FontId {
    match kind {
        F::Reg => FontId::new(size, FontFamily::Name("Inter".into())),
        F::Med => FontId::new(size, FontFamily::Name("Inter-Medium".into())),
        F::Sb => FontId::new(size, FontFamily::Name("Inter-SemiBold".into())),
        F::Mono => FontId::new(size, FontFamily::Monospace),
    }
}

pub fn rt(text: impl Into<String>, kind: F, size: f32, color: Color32) -> RichText {
    RichText::new(text.into())
        .font(font_id(kind, size))
        .color(color)
}

pub fn icon_rt(glyph: &str, _fill: bool, size: f32, color: Color32) -> RichText {
    RichText::new(glyph)
        .font(FontId::new(size, FontFamily::Name("Phosphor".into())))
        .color(color)
}

fn icon_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("Phosphor".into()))
}

/// Register Inter (3 weights) + Phosphor regular. Once at startup.
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        "Inter".into(),
        FontData::from_static(include_bytes!("../assets/fonts/Inter-Regular.otf")),
    );
    fonts.font_data.insert(
        "Inter-Medium".into(),
        FontData::from_static(include_bytes!("../assets/fonts/Inter-Medium.otf")),
    );
    fonts.font_data.insert(
        "Inter-SemiBold".into(),
        FontData::from_static(include_bytes!("../assets/fonts/Inter-SemiBold.otf")),
    );
    fonts.font_data.insert(
        "phosphor-regular".into(),
        egui_phosphor::Variant::Regular.font_data(),
    );
    let fallbacks: Vec<String> = vec!["phosphor-regular".into()];
    let fam = |head: &str| -> Vec<String> {
        let mut v = vec![head.to_string()];
        v.extend(fallbacks.iter().cloned());
        v
    };
    fonts
        .families
        .insert(FontFamily::Proportional, fam("Inter"));
    fonts
        .families
        .insert(FontFamily::Name("Inter".into()), fam("Inter"));
    fonts
        .families
        .insert(FontFamily::Name("Inter-Medium".into()), fam("Inter-Medium"));
    fonts.families.insert(
        FontFamily::Name("Inter-SemiBold".into()),
        fam("Inter-SemiBold"),
    );
    fonts.families.insert(
        FontFamily::Name("Phosphor".into()),
        vec!["phosphor-regular".into()],
    );
    if let Some(mono) = fonts.families.get_mut(&FontFamily::Monospace) {
        mono.extend(fallbacks.iter().cloned());
    }
    ctx.set_fonts(fonts);
}

/// Apply visuals + text styles for the palette. Call on startup, on every
/// theme toggle.
pub fn apply_visuals(ctx: &egui::Context, p: &Palette) {
    let mut v = if p.kind == ThemeKind::Dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    v.panel_fill = p.base;
    v.window_fill = p.card;
    v.window_stroke = Stroke::new(1.0_f32, p.border_strong);
    v.window_shadow = Shadow::NONE;
    v.popup_shadow = v.window_shadow;
    v.window_rounding = Rounding::same(R_CARD);
    v.faint_bg_color = p.inset;
    v.extreme_bg_color = p.inset;
    v.hyperlink_color = p.accent_text;
    v.selection.bg_fill = p.selected_bg;
    v.selection.stroke = Stroke::new(1.0_f32, p.accent);
    v.text_cursor.stroke = Stroke::new(2.0_f32, p.accent);
    v.override_text_color = Some(p.text);
    v.slider_trailing_fill = true;

    let rounding = Rounding::same(R_CTRL);
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = p.card;
    w.noninteractive.weak_bg_fill = p.inset;
    w.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.border);
    w.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.dim);
    w.noninteractive.rounding = rounding;
    w.inactive.bg_fill = p.scroll_handle;
    w.inactive.weak_bg_fill = p.inset;
    w.inactive.bg_stroke = Stroke::new(1.0_f32, p.border);
    w.inactive.fg_stroke = Stroke::new(1.0_f32, p.dim);
    w.inactive.rounding = rounding;
    w.hovered.bg_fill = p.scroll_handle_hover;
    w.hovered.weak_bg_fill = p.hover;
    w.hovered.bg_stroke = Stroke::new(1.0_f32, p.border_strong);
    w.hovered.fg_stroke = Stroke::new(1.0_f32, p.text);
    w.hovered.rounding = rounding;
    w.active.bg_fill = p.accent;
    w.active.weak_bg_fill = p.pressed;
    w.active.bg_stroke = Stroke::new(1.0_f32, p.accent);
    w.active.fg_stroke = Stroke::new(1.0_f32, p.text);
    w.active.rounding = rounding;
    w.open.bg_fill = p.hover;
    w.open.weak_bg_fill = p.hover;
    w.open.bg_stroke = Stroke::new(1.0_f32, p.border_strong);
    w.open.fg_stroke = Stroke::new(1.0_f32, p.text);
    w.open.rounding = rounding;

    let mut style = egui::Style {
        visuals: v,
        ..Default::default()
    };
    style.spacing.item_spacing = egui::vec2(G2, G2);
    style.spacing.button_padding = egui::vec2(G3, G2);
    style.spacing.window_margin = Margin::same(G4);
    style.spacing.menu_margin = Margin::same(G2);
    style.spacing.slider_width = 240.0;
    style.spacing.slider_rail_height = 6.0;
    style.spacing.interact_size = egui::vec2(40.0, H_CTRL);
    // Solid scrollbars reserve their gutter, so a handle can never paint over
    // a label or a value. The gutter is a fixed width at every window size.
    let mut scroll = egui::style::ScrollStyle::solid();
    scroll.bar_width = 6.0;
    scroll.bar_inner_margin = 3.0;
    scroll.bar_outer_margin = 0.0;
    scroll.handle_min_length = 24.0;
    scroll.floating = false;
    style.spacing.scroll = scroll;
    style
        .text_styles
        .insert(egui::TextStyle::Body, font_id(F::Reg, 13.5));
    style
        .text_styles
        .insert(egui::TextStyle::Button, font_id(F::Med, 13.0));
    style
        .text_styles
        .insert(egui::TextStyle::Heading, font_id(F::Sb, 20.0));
    style
        .text_styles
        .insert(egui::TextStyle::Monospace, font_id(F::Mono, 12.0));
    style
        .text_styles
        .insert(egui::TextStyle::Small, font_id(F::Reg, 11.5));
    ctx.set_style(style);
}

// ---------------------------------------------------------------- painting
/// Paint text with its ink bounds centred on `center`, so an icon and a label
/// in the same row share one optical centre.
pub fn paint_centered(
    painter: &egui::Painter,
    center: Pos2,
    text: &str,
    font: FontId,
    color: Color32,
) {
    if text.is_empty() {
        return;
    }
    let galley = painter.layout_no_wrap(text.to_string(), font, color);
    let pos = center - galley.mesh_bounds.center().to_vec2();
    painter.galley(pos, galley, color);
}

/// Paint text left-aligned at `x`, vertically centred on `cy`.
pub fn paint_left_centered(
    painter: &egui::Painter,
    x: f32,
    cy: f32,
    text: &str,
    font: FontId,
    color: Color32,
) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    let galley = painter.layout_no_wrap(text.to_string(), font, color);
    let pos = Pos2::new(
        x - galley.mesh_bounds.left(),
        cy - galley.mesh_bounds.center().y,
    );
    let w = galley.size().x;
    painter.galley(pos, galley, color);
    w
}

/// Width of a single-line label, for sizing chips and buttons before layout.
pub fn text_width(ui: &Ui, text: &str, font: FontId) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    ui.painter()
        .layout_no_wrap(text.to_string(), font, Color32::WHITE)
        .size()
        .x
}

/// Flat surface: fill plus a 1 px border, nothing else. The old raised /
/// inset names stay so call sites keep reading by role, but both paint the
/// same flat shape; there is no shadow, highlight or inner line anywhere.
pub fn raised_surface(
    painter: &egui::Painter,
    rect: Rect,
    rounding: f32,
    _p: &Palette,
    fill: Color32,
    border: Color32,
    _lift: f32,
) {
    if fill.a() > 0 {
        painter.rect_filled(rect, rounding, fill);
    }
    if border.a() > 0 {
        painter.rect_stroke(rect, rounding, Stroke::new(1.0_f32, border));
    }
}

/// Flat inset surface (tracks, wells): same flat fill plus border.
pub fn inset_surface(
    painter: &egui::Painter,
    rect: Rect,
    rounding: f32,
    _p: &Palette,
    fill: Color32,
    border: Color32,
) {
    if fill.a() > 0 {
        painter.rect_filled(rect, rounding, fill);
    }
    if border.a() > 0 {
        painter.rect_stroke(rect, rounding, Stroke::new(1.0_f32, border));
    }
}

/// Focus ring: a 2 px accent outline just outside the exact control that has
/// keyboard focus. Nothing else is ever ringed.
pub fn focus_ring(painter: &egui::Painter, rect: Rect, rounding: f32, focused: bool, p: &Palette) {
    if focused {
        painter.rect_stroke(
            rect.expand(2.0),
            rounding + 2.0,
            Stroke::new(2.0_f32, p.accent_ring),
        );
    }
}

// ---------------------------------------------------------------- widgets
/// Sidebar navigation row: icon and label left-aligned on one centre line.
/// Selected is a flat tint; hover is a flat fill. No bar, no glow.
pub fn nav_row(ui: &mut Ui, p: &Palette, glyph: &str, label: &str, selected: bool) -> Response {
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, H_NAV), Sense::click());
    let painter = ui.painter();
    if selected {
        painter.rect_filled(rect, R_CTRL, p.selected_bg);
    } else if resp.hovered() {
        painter.rect_filled(rect, R_CTRL, p.hover);
    }
    focus_ring(painter, rect, R_CTRL, resp.has_focus(), p);
    let icon_color = if selected { p.accent_text } else { p.dim };
    // 20 px icon box at +12, 12 px gap, label after it: every row shares
    // the same icon centre x and the same label x.
    paint_centered(
        painter,
        Pos2::new(rect.left() + G3 + 10.0, rect.center().y),
        glyph,
        icon_font(18.0),
        icon_color,
    );
    paint_left_centered(
        painter,
        rect.left() + G3 + 20.0 + G3,
        rect.center().y,
        label,
        font_id(if selected { F::Sb } else { F::Med }, 13.5),
        if selected { p.text } else { p.dim },
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BtnKind {
    Primary,
    Secondary,
    Ghost,
    Danger,
    DangerFilled,
}

/// Flat button: fill plus border, darker while pressed.
/// `width` 0 means "fit the label".
pub fn button(
    ui: &mut Ui,
    p: &Palette,
    kind: BtnKind,
    label: &str,
    width: f32,
    height: f32,
    enabled: bool,
) -> Response {
    button_icon(ui, p, kind, None, label, width, height, enabled)
}

/// Button with an optional leading icon. Icon and label are centred as one
/// group, and the label sits on the icon's optical centre line.
#[allow(clippy::too_many_arguments)]
pub fn button_icon(
    ui: &mut Ui,
    p: &Palette,
    kind: BtnKind,
    glyph: Option<&str>,
    label: &str,
    width: f32,
    height: f32,
    enabled: bool,
) -> Response {
    let label_font = font_id(F::Med, 13.0);
    let text_w = text_width(ui, label, label_font.clone());
    let glyph_w = glyph
        .map(|g| text_width(ui, g, icon_font(16.0)))
        .unwrap_or(0.0);
    let icon_w = if glyph.is_some() { glyph_w + G2 } else { 0.0 };
    let w = if width > 0.0 {
        width
    } else {
        (text_w + icon_w + G3 * 2.0).max(H_CTRL)
    };
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, height), sense);
    let down = enabled && resp.is_pointer_button_down_on();
    let hovered = enabled && resp.hovered();

    let (fill, fg, border, lift) = match kind {
        BtnKind::Primary => {
            let f = if !enabled {
                p.inset
            } else if down {
                p.accent_pressed
            } else if hovered {
                p.accent_hover
            } else {
                p.accent
            };
            (
                f,
                if enabled { p.on_accent } else { p.faint },
                if enabled { p.accent_pressed } else { p.border },
                if enabled { 3.0 } else { 0.0 },
            )
        }
        BtnKind::DangerFilled => {
            // The filled danger surface is a deeper red than the danger text
            // token so a white label keeps WCAG AA contrast on it.
            let base = p.danger.gamma_multiply(0.72);
            let f = if !enabled {
                p.inset
            } else if down {
                base.gamma_multiply(0.85)
            } else if hovered {
                base.gamma_multiply(1.10)
            } else {
                base
            };
            (
                f,
                if enabled { Color32::WHITE } else { p.faint },
                if enabled {
                    p.danger.gamma_multiply(0.7)
                } else {
                    p.border
                },
                if enabled { 3.0 } else { 0.0 },
            )
        }
        BtnKind::Secondary => {
            let f = if !enabled {
                p.inset
            } else if down {
                p.pressed
            } else if hovered {
                p.hover
            } else {
                p.raised
            };
            (
                f,
                if enabled { p.text } else { p.faint },
                p.border,
                if enabled && !down { 2.0 } else { 0.0 },
            )
        }
        BtnKind::Ghost => (
            if !enabled {
                Color32::TRANSPARENT
            } else if down {
                p.pressed
            } else if hovered {
                p.hover
            } else {
                Color32::TRANSPARENT
            },
            if enabled { p.dim } else { p.faint },
            Color32::TRANSPARENT,
            0.0,
        ),
        BtnKind::Danger => (
            if !enabled {
                p.inset
            } else if down {
                p.pressed
            } else if hovered {
                p.hover
            } else {
                p.raised
            },
            if enabled { p.danger } else { p.faint },
            if enabled {
                p.danger.gamma_multiply(0.45)
            } else {
                p.border
            },
            if enabled && !down { 2.0 } else { 0.0 },
        ),
    };

    let _ = lift;
    let painter = ui.painter();
    if fill.a() > 0 {
        painter.rect_filled(rect, R_CTRL, fill);
    }
    if border.a() > 0 {
        painter.rect_stroke(rect, R_CTRL, Stroke::new(1.0_f32, border));
    }
    focus_ring(painter, rect, R_CTRL, resp.has_focus(), p);

    let cy = rect.center().y;
    let total = text_w + icon_w;
    let start_x = rect.center().x - total / 2.0;
    if let Some(g) = glyph {
        paint_centered(
            painter,
            Pos2::new(start_x + glyph_w * 0.5, cy),
            g,
            icon_font(16.0),
            fg,
        );
        paint_left_centered(painter, start_x + glyph_w + G2, cy, label, label_font, fg);
    } else {
        paint_centered(painter, rect.center(), label, label_font, fg);
    }
    if hovered && kind != BtnKind::Ghost {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// Square icon-only button, used by the log toolbar and the window header.
pub fn icon_button(
    ui: &mut Ui,
    p: &Palette,
    kind: BtnKind,
    glyph: &str,
    size: f32,
    enabled: bool,
) -> Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(size, size), sense);
    let down = enabled && resp.is_pointer_button_down_on();
    let hovered = enabled && resp.hovered();
    let (fill, fg, border) = match kind {
        BtnKind::Primary => (
            if !enabled {
                p.inset
            } else if down {
                p.accent_pressed
            } else if hovered {
                p.accent_hover
            } else {
                p.accent
            },
            if enabled { p.on_accent } else { p.faint },
            p.accent_pressed,
        ),
        BtnKind::Danger => (
            if !enabled {
                p.inset
            } else if hovered {
                p.hover
            } else {
                p.raised
            },
            if enabled { p.danger } else { p.faint },
            p.border,
        ),
        _ => (
            if !enabled {
                p.inset
            } else if down {
                p.pressed
            } else if hovered {
                p.hover
            } else {
                p.raised
            },
            if enabled { p.text } else { p.faint },
            p.border,
        ),
    };
    let _ = down;
    let painter = ui.painter();
    // Ghost icon buttons stay bare until hover; others are flat fill+border.
    if fill.a() > 0 {
        painter.rect_filled(rect, R_CTRL, fill);
    }
    if kind != BtnKind::Ghost && border.a() > 0 {
        painter.rect_stroke(rect, R_CTRL, Stroke::new(1.0_f32, border));
    }
    focus_ring(painter, rect, R_CTRL, resp.has_focus(), p);
    paint_centered(painter, rect.center(), glyph, icon_font(17.0), fg);
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// Switch with an animated knob. The track is inset when off and accent when
/// on, so the state reads from shape as well as colour.
pub fn switch(ui: &mut Ui, p: &Palette, id: &str, on: &mut bool, enabled: bool) -> bool {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(W_SWITCH, H_SWITCH), sense);
    let mut changed = false;
    if enabled && resp.clicked() {
        *on = !*on;
        changed = true;
    }
    let t = ui.ctx().animate_bool(egui::Id::new(id), *on);
    paint_switch(ui.painter(), rect, p, t, enabled, resp.has_focus());
    if enabled && resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    changed
}

/// Neutral chip for header facts: flat card ground, dim text, hairline.
pub fn chip(ui: &mut Ui, p: &Palette, glyph: Option<&str>, text: &str) -> Response {
    let font = font_id(F::Med, 12.0);
    let text_w = text_width(ui, text, font.clone());
    let glyph_w = glyph
        .map(|g| text_width(ui, g, icon_font(14.0)))
        .unwrap_or(0.0);
    let icon_w = if glyph.is_some() { glyph_w + G2 } else { 0.0 };
    let (rect, resp) = ui.allocate_exact_size(
        Vec2::new(text_w + icon_w + G3 * 2.0, H_CHIP),
        Sense::hover(),
    );
    let painter = ui.painter();
    inset_surface(painter, rect, H_CHIP * 0.5, p, p.card, p.border);
    let start_x = rect.left() + G3;
    if let Some(g) = glyph {
        paint_centered(
            painter,
            Pos2::new(start_x + glyph_w * 0.5, rect.center().y),
            g,
            icon_font(14.0),
            p.dim,
        );
        paint_left_centered(
            painter,
            start_x + glyph_w + G2,
            rect.center().y,
            text,
            font,
            p.dim,
        );
    } else {
        paint_centered(painter, rect.center(), text, font, p.dim);
    }
    resp
}

/// Tone chip: coloured text on a tinted ground, optional glyph. Used for
/// plan chips, category counts and state badges where the colour carries
/// meaning (active, warning, ok) and the text stays whole.
pub fn chip_tone(
    ui: &mut Ui,
    p: &Palette,
    glyph: Option<&str>,
    text: &str,
    fg: Color32,
) -> Response {
    let font = font_id(F::Med, 12.0);
    let text_w = text_width(ui, text, font.clone());
    let glyph_w = glyph
        .map(|g| text_width(ui, g, icon_font(14.0)))
        .unwrap_or(0.0);
    let icon_w = if glyph.is_some() { glyph_w + G2 } else { 0.0 };
    let (rect, resp) = ui.allocate_exact_size(
        Vec2::new(text_w + icon_w + G3 * 2.0, H_CHIP),
        Sense::hover(),
    );
    let painter = ui.painter();
    painter.rect_filled(rect, H_CHIP * 0.5, tint(p, fg));
    painter.rect_stroke(
        rect,
        H_CHIP * 0.5,
        Stroke::new(1.0_f32, fg.gamma_multiply(0.4)),
    );
    let start_x = rect.left() + G3;
    if let Some(g) = glyph {
        paint_centered(
            painter,
            Pos2::new(start_x + glyph_w * 0.5, rect.center().y),
            g,
            icon_font(14.0),
            fg,
        );
        paint_left_centered(
            painter,
            start_x + glyph_w + G2,
            rect.center().y,
            text,
            font,
            fg,
        );
    } else {
        paint_centered(painter, rect.center(), text, font, fg);
    }
    resp
}

/// Card title row: icon chip, big title, one short muted line under it.
/// The skim hierarchy every page shares: title first, detail second.
pub fn card_title(ui: &mut Ui, p: &Palette, glyph: &str, title: &str, sub: &str) {
    let width = ui.available_width();
    let h = if sub.is_empty() { 36.0 } else { 52.0 };
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, h), Sense::hover());
    let painter = ui.painter();
    let chip = Rect::from_min_size(rect.min, Vec2::splat(36.0));
    painter.rect_filled(chip, R_CTRL, tint(p, p.accent_text));
    painter.rect_stroke(chip, R_CTRL, Stroke::new(1.0_f32, p.border));
    paint_centered(
        painter,
        chip.center(),
        glyph,
        icon_font(19.0),
        p.accent_text,
    );
    let text_x = rect.left() + 36.0 + G3;
    let text_w = (rect.right() - text_x).max(0.0);
    paint_elided(
        painter,
        Rect::from_min_size(Pos2::new(text_x, rect.top()), Vec2::new(text_w, 24.0)),
        title,
        font_id(F::Sb, 17.0),
        p.text,
        false,
    );
    if !sub.is_empty() {
        paint_elided(
            painter,
            Rect::from_min_size(
                Pos2::new(text_x, rect.top() + 24.0),
                Vec2::new(text_w, 24.0),
            ),
            sub,
            font_id(F::Reg, 12.5),
            p.dim,
            false,
        );
    }
}

/// Mix a status colour into the card ground for pill backgrounds. The blend
/// strength is tuned per theme so the pill text keeps WCAG AA contrast on it
/// (checked by the `pill_text_meets_wcag_aa` test).
pub fn tint(p: &Palette, color: Color32) -> Color32 {
    let strength: f32 = match p.kind {
        ThemeKind::Dark => 0.12,
        ThemeKind::Light => 0.10,
    };
    // Composite the (possibly translucent) card over the opaque base first:
    // Color32 channels are premultiplied, so reading them raw would darken
    // the ground and cost contrast. On an opaque window the card is already
    // solid, so no compositing is needed.
    let ground = if p.opaque {
        p.card
    } else {
        composite(p.card, p.base_solid)
    };
    let mix =
        |a: u8, b: u8| -> u8 { (a as f32 * (1.0 - strength) + b as f32 * strength).round() as u8 };
    Color32::from_rgb(
        mix(ground.r(), color.r()),
        mix(ground.g(), color.g()),
        mix(ground.b(), color.b()),
    )
}

/// Composite a premultiplied translucent colour over an opaque ground.
pub fn composite(fg: Color32, ground: Color32) -> Color32 {
    let inv = 1.0 - fg.a() as f32 / 255.0;
    let mix = |f: u8, g: u8| -> u8 { (f as f32 + g as f32 * inv).round().min(255.0) as u8 };
    Color32::from_rgb(
        mix(fg.r(), ground.r()),
        mix(fg.g(), ground.g()),
        mix(fg.b(), ground.b()),
    )
}

/// Paint one line of text, elided with an ellipsis when it does not fit
/// `rect.width()`. Never overflows the rect it is given.
pub fn paint_elided(
    painter: &egui::Painter,
    rect: Rect,
    text: &str,
    font: FontId,
    color: Color32,
    align_right: bool,
) {
    if text.is_empty() || rect.width() <= 0.0 {
        return;
    }
    let mut job = egui::text::LayoutJob::single_section(
        text.to_string(),
        egui::TextFormat {
            font_id: font,
            color,
            ..Default::default()
        },
    );
    job.wrap = egui::text::TextWrapping {
        max_width: rect.width(),
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    let galley = painter.layout_job(job);
    let x = if align_right {
        rect.right() - galley.size().x
    } else {
        rect.left()
    };
    let y = rect.center().y - galley.size().y / 2.0;
    // Clip to the rect as a second guard: elision is the first, but a
    // glyph must never paint outside the box it was given.
    painter
        .with_clip_rect(rect)
        .galley(Pos2::new(x, y), galley, color);
}

/// Height a wrapped paragraph will take at `width`, so a card can reserve
/// exactly the space its text needs instead of guessing.
pub fn wrapped_height(ui: &Ui, text: &str, font: FontId, width: f32) -> f32 {
    if text.is_empty() || width <= 0.0 {
        return 0.0;
    }
    let mut job = egui::text::LayoutJob::single_section(
        text.to_string(),
        egui::TextFormat {
            font_id: font,
            color: Color32::WHITE,
            ..Default::default()
        },
    );
    job.wrap = egui::text::TextWrapping {
        max_width: width,
        max_rows: usize::MAX,
        break_anywhere: false,
        overflow_character: Some('…'),
    };
    ui.painter().layout_job(job).size().y
}

/// Paint a wrapped paragraph inside `rect`, top-left aligned, clipped to the
/// rect. Returns the height it used.
pub fn paint_wrapped(
    painter: &egui::Painter,
    rect: Rect,
    text: &str,
    font: FontId,
    color: Color32,
) -> f32 {
    if text.is_empty() || rect.width() <= 0.0 {
        return 0.0;
    }
    let mut job = egui::text::LayoutJob::single_section(
        text.to_string(),
        egui::TextFormat {
            font_id: font,
            color,
            ..Default::default()
        },
    );
    job.wrap = egui::text::TextWrapping {
        max_width: rect.width(),
        max_rows: usize::MAX,
        break_anywhere: false,
        overflow_character: Some('…'),
    };
    let galley = painter.layout_job(job);
    let h = galley.size().y;
    painter.with_clip_rect(rect).galley(rect.min, galley, color);
    h
}

/// Flat card: fill, 1 px border, 12 px radius, PAD_CARD padding on all
/// four sides, full available width.
pub fn card<R>(ui: &mut Ui, p: &Palette, add: impl FnOnce(&mut Ui) -> R) -> R {
    let width = ui.available_width();
    let inner = (width - PAD_CARD * 2.0).max(0.0);
    let resp = egui::Frame::none()
        .fill(p.card)
        .stroke(Stroke::new(1.0_f32, p.border))
        .rounding(R_CARD)
        .inner_margin(Margin::same(PAD_CARD))
        .shadow(Shadow::NONE)
        .show(ui, |ui| {
            ui.set_min_width(inner);
            ui.set_max_width(inner);
            add(ui)
        });
    resp.inner
}

/// Flat progress track with a flat fill.
pub fn progress_bar(ui: &mut Ui, p: &Palette, frac: f32, color: Color32) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, H_PROGRESS), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, H_PROGRESS * 0.5, p.inset);
    painter.rect_stroke(rect, H_PROGRESS * 0.5, Stroke::new(1.0_f32, p.border));
    let f = frac.clamp(0.0, 1.0);
    if f > 0.0 {
        let fill_w = (rect.width() * f).max(H_PROGRESS).min(rect.width());
        let fill = Rect::from_min_size(rect.min, Vec2::new(fill_w, H_PROGRESS));
        painter.rect_filled(fill, H_PROGRESS * 0.5, color);
    }
}

/// Full-width APPLY button. While `busy_fraction` is Some, it becomes
/// progress-in-place: fill fraction + percent + step label inside it.
pub fn apply_button(
    ui: &mut Ui,
    p: &Palette,
    label: &str,
    enabled: bool,
    busy_fraction: Option<f32>,
    busy_label: &str,
) -> Response {
    let width = ui.available_width();
    let sense = if enabled && busy_fraction.is_none() {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, H_APPLY), sense);
    let painter = ui.painter();
    let rounding = R_CARD;
    if let Some(frac) = busy_fraction {
        let f = if frac.is_finite() {
            frac.clamp(0.0, 1.0)
        } else {
            0.0
        };
        painter.rect_filled(rect, rounding, p.inset);
        painter.rect_stroke(rect, rounding, Stroke::new(1.0_f32, p.border));
        if f > 0.0 {
            let fill = Rect::from_min_size(
                rect.min,
                Vec2::new(
                    (rect.width() * f).max(H_APPLY).min(rect.width()),
                    rect.height(),
                ),
            );
            let clipped = painter.with_clip_rect(rect);
            clipped.rect_filled(fill, rounding, p.selected_bg);
        }
        let text = format!("{:.0}%  {}", f * 100.0, busy_label);
        paint_centered(painter, rect.center(), &text, font_id(F::Sb, 15.0), p.text);
        return resp;
    }
    let down = enabled && resp.is_pointer_button_down_on();
    let hovered = enabled && resp.hovered();
    let fill = if !enabled {
        p.inset
    } else if down {
        p.accent_pressed
    } else if hovered {
        p.accent_hover
    } else {
        p.accent
    };
    painter.rect_filled(rect, rounding, fill);
    painter.rect_stroke(
        rect,
        rounding,
        Stroke::new(1.0_f32, if enabled { p.accent_pressed } else { p.border }),
    );
    focus_ring(painter, rect, rounding, resp.has_focus(), p);
    let fg = if enabled { p.on_accent } else { p.faint };
    paint_centered(painter, rect.center(), label, font_id(F::Sb, 16.0), fg);
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// Live graph: grid, flat line, light fill under. `points` are (x 0..1,
/// y 0..1) already normalised by the caller from real samples.
pub fn paint_graph(painter: &egui::Painter, rect: Rect, p: &Palette, points: &[(f32, f32)]) {
    // Horizontal gridlines.
    for i in 0..=3 {
        let y = rect.top() + rect.height() * (i as f32 / 3.0);
        painter.line_segment(
            [Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)],
            Stroke::new(1.0_f32, p.border),
        );
    }
    if points.len() < 2 {
        return;
    }
    let to_pos = |pt: (f32, f32)| {
        Pos2::new(
            rect.left() + rect.width() * pt.0.clamp(0.0, 1.0),
            rect.bottom() - rect.height() * pt.1.clamp(0.0, 1.0),
        )
    };
    let pts: Vec<Pos2> = points.iter().copied().map(to_pos).collect();
    // Fill under the line.
    let mut mesh = egui::epaint::Mesh::default();
    for (i, pos) in pts.iter().enumerate() {
        mesh.colored_vertex(*pos, p.accent.gamma_multiply(0.18));
        mesh.colored_vertex(
            Pos2::new(pos.x, rect.bottom()),
            p.accent.gamma_multiply(0.03),
        );
        if i > 0 {
            let b = (i as u32) * 2;
            mesh.add_triangle(b - 2, b - 1, b);
            mesh.add_triangle(b - 1, b + 1, b);
        }
    }
    painter.add(Shape::mesh(mesh));
    painter.add(Shape::line(pts.clone(), Stroke::new(2.0_f32, p.accent)));
    if let Some(last) = pts.last() {
        painter.circle_filled(*last, 3.5, p.accent);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WCAG 2.x relative luminance of an sRGB colour.
    fn luminance(c: Color32) -> f32 {
        let lin = |v: u8| -> f32 {
            let s = v as f32 / 255.0;
            if s <= 0.03928 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
    }

    /// Contrast ratio between two opaque colours.
    fn contrast(a: Color32, b: Color32) -> f32 {
        let (la, lb) = (luminance(a), luminance(b));
        let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
        (hi + 0.05) / (lo + 0.05)
    }

    /// Composite a translucent colour over an opaque ground. Color32 stores
    /// premultiplied channels, so the source channel is added as-is and the
    /// ground is scaled by the inverse alpha.
    fn over(fg: Color32, ground: Color32) -> Color32 {
        let inv = 1.0 - fg.a() as f32 / 255.0;
        let mix = |f: u8, g: u8| -> u8 { (f as f32 + g as f32 * inv).round().min(255.0) as u8 };
        Color32::from_rgb(
            mix(fg.r(), ground.r()),
            mix(fg.g(), ground.g()),
            mix(fg.b(), ground.b()),
        )
    }

    fn grounds(p: &Palette) -> Vec<(&'static str, Color32)> {
        vec![
            ("base", p.base_solid),
            ("sidebar", over(p.sidebar, p.base_solid)),
            ("card", over(p.card, p.base_solid)),
            ("inset", over(p.inset, p.base_solid)),
            ("raised", over(p.raised, p.base_solid)),
        ]
    }

    #[test]
    fn text_tokens_meet_wcag_aa() {
        for kind in [ThemeKind::Dark, ThemeKind::Light] {
            {
                let p = palette(kind);
                for (name, ground) in grounds(&p) {
                    for (token, color) in [
                        ("text", p.text),
                        ("dim", p.dim),
                        ("faint", p.faint),
                        ("accent_text", p.accent_text),
                        ("success", p.success),
                        ("warning", p.warning),
                        ("danger", p.danger),
                    ] {
                        let ratio = contrast(color, ground);
                        assert!(
                            ratio >= 4.5,
                            "{kind:?} {token} on {name}: {ratio:.2}:1 < 4.5:1"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn button_labels_meet_wcag_aa() {
        for kind in [ThemeKind::Dark, ThemeKind::Light] {
            let p = palette(kind);
            for (name, bg, fg) in [
                ("primary", p.accent, p.on_accent),
                ("primary hover", p.accent_hover, p.on_accent),
                ("primary pressed", p.accent_pressed, p.on_accent),
                (
                    "danger filled",
                    p.danger.gamma_multiply(0.72),
                    Color32::WHITE,
                ),
            ] {
                let ratio = contrast(fg, bg);
                assert!(ratio >= 4.5, "{kind:?} {name}: {ratio:.2}:1 < 4.5:1");
            }
        }
    }

    #[test]
    fn pill_text_meets_wcag_aa() {
        for kind in [ThemeKind::Dark, ThemeKind::Light] {
            {
                let p = palette(kind);
                let card = over(p.card, p.base_solid);
                for (name, color) in [
                    ("text", p.text),
                    ("faint", p.faint),
                    ("accent_text", p.accent_text),
                    ("success", p.success),
                    ("warning", p.warning),
                    ("danger", p.danger),
                    ("dim", p.dim),
                ] {
                    let ground = over(tint(&p, color), card);
                    let ratio = contrast(color, ground);
                    assert!(ratio >= 4.5, "{kind:?} pill {name}: {ratio:.2}:1 < 4.5:1");
                }
            }
        }
    }

    #[test]
    fn grid_constants_are_on_the_grid() {
        for v in [
            G1,
            G2,
            G3,
            G4,
            G5,
            G6,
            H_CTRL,
            H_CTRL_SM,
            H_ROW,
            H_NAV,
            H_APPLY,
            H_CHIP,
            H_PILL,
            H_STATUS,
            H_HEADER,
            H_SWITCH,
            W_SWITCH,
            H_MODE_CARD,
            H_PROGRESS,
            PAD_CARD,
            PAD_INSET,
            SIDEBAR_W,
            SCROLL_GUTTER,
            H_STAT_CARD,
            H_GRAPH_CARD,
            R_CTRL,
            R_CARD,
            H_TABLE_ROW,
        ] {
            assert!(
                (v / G1).fract() == 0.0,
                "{v} is not a multiple of the {G1} px grid"
            );
        }
    }

    #[test]
    fn palettes_are_flat_and_opaque() {
        for kind in [ThemeKind::Dark, ThemeKind::Light] {
            {
                let p = palette(kind);
                assert_eq!(p.base.a(), 255, "flat base must be solid");
                assert_eq!(p.card.a(), 255, "flat card must be solid");
                assert!(p.opaque);
                assert_eq!(p.border.a(), 255, "flat border must be solid");
            }
        }
    }

    #[test]
    fn on_accent_meets_aa_on_accent_fills() {
        for kind in [ThemeKind::Dark, ThemeKind::Light] {
            let p = palette(kind);
            for bg in [p.accent, p.accent_hover, p.accent_pressed] {
                let ratio = contrast(p.on_accent, bg);
                assert!(ratio >= 4.5, "{kind:?} on_accent {ratio:.2} < 4.5");
            }
            // Accent text carries the words on the card ground.
            let card = over(p.card, p.base_solid);
            assert!(contrast(p.accent_text, card) >= 4.5);
        }
    }
}
