//! Copyright (c) 2026 iK4w4. Licensed under the PolyForm Noncommercial License 1.0.0; see LICENSE.
//!
//! Design system: glass surfaces over a translucent base, neumorphic depth
//! (soft raised and inset shadows), one accent colour, Inter text, Phosphor
//! icons. Dark and light palettes share the same geometry; only colour changes.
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
pub const R_CTRL: f32 = 12.0;
pub const R_CARD: f32 = 16.0;

/// Fixed control heights, all multiples of 4.
pub const H_CTRL: f32 = 36.0;
pub const H_CTRL_SM: f32 = 32.0;
#[allow(dead_code)]
pub const H_ROW: f32 = 40.0;
pub const H_NAV: f32 = 52.0;
pub const H_APPLY: f32 = 60.0;
pub const H_CHIP: f32 = 28.0;
#[allow(dead_code)]
pub const H_PILL: f32 = 24.0;
pub const H_STATUS: f32 = 32.0;
pub const H_HEADER: f32 = 56.0;
pub const H_SWITCH: f32 = 24.0;
pub const W_SWITCH: f32 = 44.0;
pub const H_SEG: f32 = 56.0;
pub const H_PROGRESS: f32 = 8.0;

/// Card surface as one shape, so it can be reserved before content is laid
/// out and painted underneath it (equal-height columns).
pub fn card_shape(rect: Rect, p: &Palette) -> Shape {
    let mut parts: Vec<Shape> = Vec::new();
    let shadow = Shadow {
        offset: egui::vec2(0.0, 3.0),
        blur: 12.0,
        spread: 0.0,
        color: p.shadow,
    };
    parts.push(Shape::Rect(shadow.as_shape(rect, R_CARD)));
    parts.push(Shape::Rect(RectShape::new(
        rect,
        R_CARD,
        p.card,
        Stroke::new(1.0_f32, p.border),
    )));
    let inset = R_CARD.min(rect.width() * 0.5);
    if rect.width() > inset * 2.0 + 2.0 {
        let hl = Rect::from_min_max(
            Pos2::new(rect.left() + inset, rect.top() + 0.5),
            Pos2::new(rect.right() - inset, rect.top() + 1.5),
        );
        parts.push(Shape::Rect(RectShape::filled(hl, 0.5, p.highlight)));
    }
    Shape::Vec(parts)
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
    if on && enabled {
        soft_shadow(
            painter,
            rect,
            H_SWITCH * 0.5,
            egui::vec2(0.0, 1.0),
            6.0,
            p.accent.gamma_multiply(0.35),
        );
    }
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
    soft_shadow(
        painter,
        Rect::from_center_size(
            Pos2::new(knob_x, rect.center().y),
            Vec2::splat(knob_r * 2.0),
        ),
        knob_r,
        egui::vec2(0.0, 1.0),
        4.0,
        Color32::from_black_alpha(70),
    );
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
        raised_surface(
            painter,
            knob,
            knob_r,
            p,
            if resp.hovered() || resp.dragged() {
                p.text
            } else {
                p.dim
            },
            p.border_strong,
            2.0,
        );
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
pub const PAD_CARD: f32 = 16.0;
pub const PAD_INSET: f32 = 12.0;

/// Sidebar width and the reserved scrollbar gutter.
pub const SIDEBAR_W: f32 = 104.0;
pub const SCROLL_GUTTER: f32 = 16.0;

/// Reactor cockpit geometry, all on the 4 px grid.
pub const H_HERO: f32 = 336.0;
pub const H_GAUGE_CARD: f32 = 168.0;
pub const H_GRAPH_CARD: f32 = 244.0;
pub const RING_MAX: f32 = 288.0;
pub const GAUGE_ARC: f32 = 160.0;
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

/// Colour tokens. Every fill that sits on the window base is translucent so
/// the desktop shows through when the platform backdrop is available; the
/// same tokens stay readable when the window is opaque.
#[derive(Clone, Copy)]
pub struct Palette {
    pub kind: ThemeKind,
    /// Window base. Alpha < 255 when the glass backdrop is active.
    pub base: Color32,
    /// Fully opaque base, used when the platform cannot do transparency.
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
    pub highlight: Color32,
    pub shadow: Color32,
    pub inset_shadow: Color32,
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
    /// Bright reactor cyan for ring/gauge/graph strokes (decoration).
    pub reactor: Color32,
    /// Dim reactor track colour.
    pub reactor_dim: Color32,
    /// Glow colour painted under reactor strokes.
    pub glow: Color32,
    /// True when the palette is being drawn over an opaque window.
    pub opaque: bool,
}

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    Color32::from_rgba_premultiplied(
        ((r as u16 * a as u16) / 255) as u8,
        ((g as u16 * a as u16) / 255) as u8,
        ((b as u16 * a as u16) / 255) as u8,
        a,
    )
}

/// Palette for a theme. `glass` false returns fully opaque surfaces, which is
/// the graceful fallback when the platform cannot blend the window.
///
/// Every text colour below is checked against its grounds by the
/// `text_tokens_meet_wcag_aa` test: 4.5:1 minimum on card, base and inset.
pub fn palette(kind: ThemeKind, glass: bool) -> Palette {
    match kind {
        ThemeKind::Dark => Palette {
            kind,
            base: if glass {
                rgba(5, 11, 19, 238)
            } else {
                rgb(5, 11, 19)
            },
            base_solid: rgb(5, 11, 19),
            sidebar: if glass {
                rgba(7, 15, 25, 212)
            } else {
                rgb(7, 15, 25)
            },
            card: if glass {
                rgba(10, 23, 38, 200)
            } else {
                rgb(10, 23, 38)
            },
            inset: if glass {
                rgba(4, 10, 18, 178)
            } else {
                rgb(4, 10, 18)
            },
            raised: if glass {
                rgba(17, 36, 56, 214)
            } else {
                rgb(17, 36, 56)
            },
            hover: if glass {
                rgba(24, 50, 74, 224)
            } else {
                rgb(24, 50, 74)
            },
            pressed: if glass {
                rgba(9, 24, 40, 224)
            } else {
                rgb(9, 24, 40)
            },
            border: rgba(94, 200, 240, 40),
            border_strong: rgba(94, 200, 240, 58),
            inset_border: rgba(0, 0, 0, 96),
            highlight: rgba(160, 230, 255, 22),
            shadow: Color32::from_black_alpha(110),
            inset_shadow: Color32::from_black_alpha(130),
            text: rgb(240, 248, 255),
            dim: rgb(178, 205, 226),
            faint: rgb(148, 180, 205),
            accent: rgb(34, 197, 238),
            accent_hover: rgb(56, 210, 248),
            accent_pressed: rgb(14, 165, 215),
            accent_text: rgb(103, 232, 249),
            accent_ring: rgb(34, 211, 238),
            on_accent: rgb(4, 26, 40),
            selected_bg: rgba(34, 197, 238, 44),
            success: rgb(74, 222, 158),
            warning: rgb(250, 204, 21),
            danger: rgb(248, 113, 113),
            scroll_handle: rgb(24, 50, 74),
            scroll_handle_hover: rgb(38, 78, 108),
            reactor: rgb(56, 220, 252),
            reactor_dim: rgba(56, 180, 230, 70),
            glow: rgba(34, 197, 238, 90),
            opaque: !glass,
        },
        ThemeKind::Light => Palette {
            kind,
            base: if glass {
                rgba(230, 241, 250, 242)
            } else {
                rgb(230, 241, 250)
            },
            base_solid: rgb(230, 241, 250),
            sidebar: if glass {
                rgba(244, 250, 255, 218)
            } else {
                rgb(244, 250, 255)
            },
            card: if glass {
                rgba(250, 253, 255, 212)
            } else {
                rgb(250, 253, 255)
            },
            inset: if glass {
                rgba(214, 232, 245, 186)
            } else {
                rgb(214, 232, 245)
            },
            raised: if glass {
                rgba(255, 255, 255, 238)
            } else {
                rgb(255, 255, 255)
            },
            hover: if glass {
                rgba(255, 255, 255, 250)
            } else {
                rgb(240, 248, 255)
            },
            pressed: if glass {
                rgba(205, 228, 244, 238)
            } else {
                rgb(205, 228, 244)
            },
            border: rgba(8, 90, 140, 46),
            border_strong: rgba(8, 90, 140, 64),
            inset_border: rgba(8, 90, 140, 40),
            highlight: rgba(255, 255, 255, 220),
            shadow: rgba(30, 80, 120, 64),
            inset_shadow: rgba(30, 80, 120, 84),
            text: rgb(8, 32, 48),
            dim: rgb(38, 74, 98),
            faint: rgb(52, 92, 118),
            accent: rgb(0, 110, 175),
            accent_hover: rgb(0, 116, 186),
            accent_pressed: rgb(0, 94, 152),
            accent_text: rgb(0, 92, 155),
            accent_ring: rgb(0, 140, 205),
            on_accent: rgb(255, 255, 255),
            selected_bg: rgba(0, 150, 210, 34),
            success: rgb(6, 95, 58),
            warning: rgb(133, 84, 0),
            danger: rgb(178, 34, 34),
            scroll_handle: rgb(160, 195, 220),
            scroll_handle_hover: rgb(120, 168, 200),
            reactor: rgb(0, 150, 210),
            reactor_dim: rgba(0, 130, 190, 80),
            glow: rgba(0, 170, 230, 70),
            opaque: !glass,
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
/// theme toggle and whenever the glass capability changes.
pub fn apply_visuals(ctx: &egui::Context, p: &Palette) {
    let mut v = if p.kind == ThemeKind::Dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    v.panel_fill = p.base;
    v.window_fill = p.card;
    v.window_stroke = Stroke::new(1.0_f32, p.border_strong);
    v.window_shadow = Shadow {
        offset: egui::vec2(0.0, 10.0),
        blur: 28.0,
        spread: 0.0,
        color: p.shadow,
    };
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

/// Soft blurred shadow behind a surface.
fn soft_shadow(
    painter: &egui::Painter,
    rect: Rect,
    rounding: f32,
    offset: Vec2,
    blur: f32,
    color: Color32,
) {
    if color.a() == 0 {
        return;
    }
    let r = rect.translate(offset);
    painter.add(Shape::Rect(
        RectShape::filled(r, Rounding::same(rounding), color).with_blur_width(blur),
    ));
}

/// Raised surface: soft drop shadow below, a light kiss above, then the fill,
/// a hairline border and a top highlight line. Used by cards, buttons, the
/// selected segment and the selected nav row.
pub fn raised_surface(
    painter: &egui::Painter,
    rect: Rect,
    rounding: f32,
    p: &Palette,
    fill: Color32,
    border: Color32,
    lift: f32,
) {
    soft_shadow(
        painter,
        rect,
        rounding,
        egui::vec2(0.0, lift),
        lift * 2.4,
        p.shadow,
    );
    soft_shadow(
        painter,
        rect,
        rounding,
        egui::vec2(0.0, -lift * 0.5),
        lift * 1.4,
        p.highlight,
    );
    painter.rect_filled(rect, rounding, fill);
    painter.rect_stroke(rect, rounding, Stroke::new(1.0_f32, border));
    // Top highlight: a 1 px line inset by the corner radius.
    let inset = rounding.min(rect.width() * 0.5);
    if rect.width() > inset * 2.0 + 2.0 {
        let hl = Rect::from_min_max(
            Pos2::new(rect.left() + inset, rect.top() + 0.5),
            Pos2::new(rect.right() - inset, rect.top() + 1.5),
        );
        painter.rect_filled(hl, 0.5, p.highlight);
    }
}

/// Inset surface: fill, a dark inner line at the top and a light one at the
/// bottom, so the surface reads as pressed into the window.
pub fn inset_surface(
    painter: &egui::Painter,
    rect: Rect,
    rounding: f32,
    p: &Palette,
    fill: Color32,
    border: Color32,
) {
    painter.rect_filled(rect, rounding, fill);
    painter.rect_stroke(rect, rounding, Stroke::new(1.0_f32, border));
    let inset = rounding.min(rect.width() * 0.5);
    if rect.width() > inset * 2.0 + 2.0 {
        let top = Rect::from_min_max(
            Pos2::new(rect.left() + inset, rect.top() + 0.5),
            Pos2::new(rect.right() - inset, rect.top() + 1.5),
        );
        painter.rect_filled(top, 0.5, p.inset_shadow);
        let bottom = Rect::from_min_max(
            Pos2::new(rect.left() + inset, rect.bottom() - 1.5),
            Pos2::new(rect.right() - inset, rect.bottom() - 0.5),
        );
        painter.rect_filled(bottom, 0.5, p.highlight);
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
/// Sidebar navigation row. Reads as a button: raised and accent-barred when
/// selected, a quiet lift on hover.
pub fn nav_row(ui: &mut Ui, p: &Palette, glyph: &str, label: &str, selected: bool) -> Response {
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, H_NAV), Sense::click());
    let painter = ui.painter();
    if selected {
        soft_shadow(painter, rect, R_CTRL, Vec2::new(0.0, 2.0), 10.0, p.glow);
        inset_surface(painter, rect, R_CTRL, p, p.selected_bg, p.border_strong);
        let bar = Rect::from_min_size(
            Pos2::new(rect.left() + G1, rect.center().y - 12.0),
            Vec2::new(3.0, 24.0),
        );
        painter.rect_filled(bar, 1.5, p.reactor);
    } else if resp.hovered() {
        painter.rect_filled(rect, R_CTRL, p.hover);
    }
    focus_ring(painter, rect, R_CTRL, resp.has_focus(), p);
    let icon_color = if selected { p.accent_text } else { p.dim };
    // Icon + label as one measured group: 20 px glyph, 4 px gap, 12 px
    // label line, centred as a 36 px block in the 52 px row.
    paint_centered(
        painter,
        Pos2::new(rect.center().x, rect.center().y - 11.0),
        glyph,
        icon_font(20.0),
        icon_color,
    );
    paint_centered(
        painter,
        Pos2::new(rect.center().x, rect.center().y + 13.0),
        label,
        font_id(if selected { F::Sb } else { F::Med }, 11.5),
        if selected { p.accent_text } else { p.dim },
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

/// Flat button with neumorphic depth: raised at rest, pressed in on click.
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

    let painter = ui.painter();
    if down {
        inset_surface(painter, rect, R_CTRL, p, fill, border);
    } else if border.a() > 0 || fill.a() > 0 {
        if lift > 0.0 {
            raised_surface(painter, rect, R_CTRL, p, fill, border, lift);
        } else {
            if fill.a() > 0 {
                painter.rect_filled(rect, R_CTRL, fill);
            }
            if border.a() > 0 {
                painter.rect_stroke(rect, R_CTRL, Stroke::new(1.0_f32, border));
            }
        }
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
    let painter = ui.painter();
    if down {
        inset_surface(painter, rect, R_CTRL, p, fill, border);
    } else {
        raised_surface(painter, rect, R_CTRL, p, fill, border, 2.0);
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

/// Neutral chip for header facts: glass ground, dim text, hairline.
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
    raised_surface(painter, rect, H_CHIP * 0.5, p, p.raised, p.border, 1.5);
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
    let font = font_id(F::Med, 12.5);
    let text_w = text_width(ui, text, font.clone());
    let glyph_w = glyph
        .map(|g| text_width(ui, g, icon_font(14.0)))
        .unwrap_or(0.0);
    let icon_w = if glyph.is_some() { glyph_w + G2 } else { 0.0 };
    let (rect, resp) = ui.allocate_exact_size(
        Vec2::new(text_w + icon_w + G3 * 2.0, H_CHIP + G1),
        Sense::hover(),
    );
    let painter = ui.painter();
    painter.rect_filled(rect, (H_CHIP + G1) * 0.5, tint(p, fg));
    painter.rect_stroke(
        rect,
        (H_CHIP + G1) * 0.5,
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

/// Glass card: translucent fill, hairline, soft raised shadow, 16 px padding
/// on all four sides, full available width.
pub fn card<R>(ui: &mut Ui, p: &Palette, add: impl FnOnce(&mut Ui) -> R) -> R {
    let width = ui.available_width();
    let inner = (width - PAD_CARD * 2.0).max(0.0);
    let resp = egui::Frame::none()
        .fill(p.card)
        .stroke(Stroke::new(1.0_f32, p.border))
        .rounding(R_CARD)
        .inner_margin(Margin::same(PAD_CARD))
        .shadow(Shadow {
            offset: egui::vec2(0.0, 3.0),
            blur: 12.0,
            spread: 0.0,
            color: p.shadow,
        })
        .show(ui, |ui| {
            ui.set_min_width(inner);
            ui.set_max_width(inner);
            add(ui)
        });
    let r = resp.response.rect;
    let inset = R_CARD.min(r.width() * 0.5);
    if r.width() > inset * 2.0 + 2.0 {
        let hl = Rect::from_min_max(
            Pos2::new(r.left() + inset, r.top() + 0.5),
            Pos2::new(r.right() - inset, r.top() + 1.5),
        );
        ui.painter().rect_filled(hl, 0.5, p.highlight);
    }
    resp.inner
}

/// Inset progress track with a raised fill.
pub fn progress_bar(ui: &mut Ui, p: &Palette, frac: f32, color: Color32) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, H_PROGRESS), Sense::hover());
    let painter = ui.painter();
    inset_surface(painter, rect, H_PROGRESS * 0.5, p, p.inset, p.inset_border);
    let f = frac.clamp(0.0, 1.0);
    if f > 0.0 {
        let fill_w = (rect.width() * f).max(H_PROGRESS);
        let fill = Rect::from_min_size(rect.min, Vec2::new(fill_w.min(rect.width()), H_PROGRESS));
        painter.rect_filled(fill, H_PROGRESS * 0.5, color);
        let hl = Rect::from_min_max(
            Pos2::new(fill.left() + H_PROGRESS * 0.5, fill.top() + 1.0),
            Pos2::new(
                (fill.right() - H_PROGRESS * 0.5).max(fill.left() + H_PROGRESS * 0.5),
                fill.top() + 2.0,
            ),
        );
        painter.rect_filled(hl, 0.5, p.highlight);
    }
}

// ------------------------------------------------------------------ cockpit
/// Points along a circular arc. Angles in radians, 0 = east, positive
/// clockwise (screen coordinates). Fraction is clamped; a zero fraction
/// yields no points so callers never paint a degenerate arc.
pub fn arc_points(center: Pos2, radius: f32, start: f32, sweep: f32, fraction: f32) -> Vec<Pos2> {
    let f = if fraction.is_finite() {
        fraction.clamp(0.0, 1.0)
    } else {
        0.0
    };
    if f <= 0.0 || radius <= 0.0 {
        return Vec::new();
    }
    let steps = ((sweep.abs() * f) / 0.05).ceil().clamp(2.0, 256.0) as usize;
    (0..=steps)
        .map(|i| {
            let a = start + sweep * f * (i as f32 / steps as f32);
            Pos2::new(center.x + radius * a.cos(), center.y + radius * a.sin())
        })
        .collect()
}

/// Stroke an arc with a soft glow underneath (layered translucent strokes,
/// cheap and static: painted once per frame the UI already draws).
#[allow(clippy::too_many_arguments)]
pub fn paint_arc(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    start: f32,
    sweep: f32,
    fraction: f32,
    width: f32,
    color: Color32,
    glow: Option<Color32>,
) {
    let pts = arc_points(center, radius, start, sweep, fraction);
    if pts.len() < 2 {
        return;
    }
    // Glow stays proportional to the stroke and never wider than the arc
    // is long: a 5% gauge arc with a 3x glow reads as a broken blob, not
    // a cap. Short arcs get a tight halo and clean round caps instead.
    let arc_len = radius * sweep.abs() * fraction.clamp(0.0, 1.0);
    if let Some(g) = glow {
        let outer = (width * 2.2).min(arc_len + width);
        let inner = (width * 1.6).min(arc_len + width * 0.5);
        painter.add(Shape::line(
            pts.clone(),
            Stroke::new(outer, g.gamma_multiply(0.22)),
        ));
        painter.add(Shape::line(
            pts.clone(),
            Stroke::new(inner, g.gamma_multiply(0.35)),
        ));
        for end in [pts.first(), pts.last()].into_iter().flatten() {
            painter.circle_filled(*end, outer * 0.5, g.gamma_multiply(0.22));
        }
    }
    painter.add(Shape::line(pts.clone(), Stroke::new(width, color)));
    // Round caps: a filled circle of exactly the stroke width at each
    // end, so the arc terminates cleanly at any fraction.
    for end in [pts.first(), pts.last()].into_iter().flatten() {
        painter.circle_filled(*end, width * 0.5, color);
    }
}

/// Outer radius of the reactor ring inside `rect`.
pub fn ring_radius(rect: Rect) -> f32 {
    (rect.width().min(rect.height()) * 0.5 - G2).max(24.0)
}

/// Inner clear radius inside the main arc: hero text is scaled to fit
/// this measured diameter, so the mode word never crowds the ring.
pub fn ring_inner_radius(rect: Rect) -> f32 {
    ring_radius(rect) * 0.715
}

/// The giant reactor ring: tick dial, segmented outer arcs, glowing main
/// arc encoding `fraction`, node dots. Pure painting, no state.
pub fn paint_reactor_ring(
    painter: &egui::Painter,
    rect: Rect,
    p: &Palette,
    fraction: f32,
    color: Color32,
    hovered: bool,
) {
    let center = rect.center();
    let r = ring_radius(rect);
    let top = -std::f32::consts::FRAC_PI_2;
    // Ambient glow disc behind the ring.
    painter.circle_filled(center, r * 0.98, p.glow.gamma_multiply(0.10));
    painter.circle_filled(center, r * 0.80, p.glow.gamma_multiply(0.07));
    // Tick dial: 72 ticks, every 6th longer.
    for i in 0..72 {
        let a = top + (i as f32 / 72.0) * std::f32::consts::TAU;
        let long = i % 6 == 0;
        let (r0, r1) = if long {
            (r * 0.925, r * 0.995)
        } else {
            (r * 0.955, r * 0.995)
        };
        let c = if long {
            p.reactor_dim
        } else {
            p.reactor_dim.gamma_multiply(0.55)
        };
        painter.line_segment(
            [
                Pos2::new(center.x + r0 * a.cos(), center.y + r0 * a.sin()),
                Pos2::new(center.x + r1 * a.cos(), center.y + r1 * a.sin()),
            ],
            Stroke::new(if long { 2.0_f32 } else { 1.0_f32 }, c),
        );
    }
    // Outer segmented arcs (decoration, fixed geometry).
    for (start_deg, sweep_deg) in [(150.0_f32, 70.0_f32), (250.0, 46.0), (320.0, 30.0)] {
        paint_arc(
            painter,
            center,
            r * 0.885,
            start_deg.to_radians(),
            sweep_deg.to_radians(),
            1.0,
            5.0,
            p.reactor_dim,
            None,
        );
    }
    // Main track + value arc.
    paint_arc(
        painter,
        center,
        r * 0.815,
        top,
        std::f32::consts::TAU,
        1.0,
        12.0,
        p.reactor_dim.gamma_multiply(0.5),
        None,
    );
    let f = if fraction.is_finite() {
        fraction.clamp(0.0, 1.0)
    } else {
        0.0
    };
    if f > 0.0 {
        paint_arc(
            painter,
            center,
            r * 0.815,
            top,
            std::f32::consts::TAU,
            f,
            if hovered { 14.0 } else { 12.0 },
            color,
            Some(p.glow),
        );
        // End node dot with halo.
        let a = top + std::f32::consts::TAU * f;
        let node = Pos2::new(
            center.x + r * 0.815 * a.cos(),
            center.y + r * 0.815 * a.sin(),
        );
        painter.circle_filled(node, 6.0, color);
    }
    // Inner hairline rings.
    painter.circle_stroke(
        center,
        r * 0.715,
        Stroke::new(1.0_f32, p.reactor_dim.gamma_multiply(0.7)),
    );
    painter.circle_stroke(
        center,
        r * 0.685,
        Stroke::new(1.0_f32, p.reactor_dim.gamma_multiply(0.4)),
    );
    // Cardinal node dots on the tick dial.
    for deg in [0.0_f32, 90.0, 180.0, 270.0] {
        let a = deg.to_radians();
        let node = Pos2::new(center.x + r * 0.96 * a.cos(), center.y + r * 0.96 * a.sin());
        painter.circle_filled(node, 3.0, color.gamma_multiply(0.85));
    }
}

/// Arc gauge (240 degree sweep, gap at the bottom) with a designed idle state: when there is no measured value
/// but the state itself is meaningful (GPU asleep, fan on its auto curve),
/// the track is dashed instead of an empty solid arc, so it reads as a
/// deliberate state and never as a missing/broken reading.
#[allow(clippy::too_many_arguments)]
pub fn paint_gauge_arc_state(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    p: &Palette,
    fraction: Option<f32>,
    color: Color32,
    designed_idle: bool,
) {
    let start = (90.0 + 60.0_f32).to_radians(); // 150 deg, lower left
    let sweep = 240.0_f32.to_radians();
    if fraction.is_none() && designed_idle {
        // Dashed track: 24 dashes over the sweep.
        for i in 0..24 {
            let a0 = start + sweep * (i as f32 / 24.0);
            paint_arc(
                painter,
                center,
                radius,
                a0,
                sweep / 24.0,
                0.55,
                8.0,
                p.reactor_dim.gamma_multiply(0.8),
                None,
            );
        }
        return;
    }
    paint_arc(
        painter,
        center,
        radius,
        start,
        sweep,
        1.0,
        10.0,
        p.reactor_dim.gamma_multiply(0.55),
        None,
    );
    if let Some(f) = fraction {
        let f = if f.is_finite() {
            f.clamp(0.0, 1.0)
        } else {
            0.0
        };
        if f > 0.0 {
            paint_arc(
                painter,
                center,
                radius,
                start,
                sweep,
                f,
                10.0,
                color,
                Some(p.glow),
            );
            // Round cap ends the arc; no node dot, no halo blob.
        }
    }
}

/// Big segmented MAXIMUM | EFFICIENT pills with sublabels. Returns
/// Some(true) when the left pill was picked, Some(false) for the right.
#[allow(clippy::too_many_arguments)]
pub fn segmented_pills(
    ui: &mut Ui,
    p: &Palette,
    left_glyph: &str,
    left_label: &str,
    left_sub: &str,
    right_glyph: &str,
    right_label: &str,
    right_sub: &str,
    left_selected: bool,
    enabled: bool,
) -> Option<bool> {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, H_SEG), Sense::hover());
    let painter = ui.painter();
    inset_surface(painter, rect, H_SEG * 0.5, p, p.inset, p.inset_border);
    let pad = G1;
    let half_w = ((rect.width() - pad * 2.0) / 2.0).max(0.0);
    let rects = [
        Rect::from_min_size(
            rect.min + Vec2::new(pad, pad),
            Vec2::new(half_w, H_SEG - pad * 2.0),
        ),
        Rect::from_min_size(
            rect.min + Vec2::new(pad + half_w, pad),
            Vec2::new(half_w, H_SEG - pad * 2.0),
        ),
    ];
    let mut picked = None;
    for (i, r) in rects.iter().enumerate() {
        let (glyph, label, sub, selected) = if i == 0 {
            (left_glyph, left_label, left_sub, left_selected)
        } else {
            (right_glyph, right_label, right_sub, !left_selected)
        };
        let resp = ui.interact(
            *r,
            ui.id().with(("seg-pill", i)),
            if enabled {
                Sense::click()
            } else {
                Sense::hover()
            },
        );
        if enabled && resp.clicked() {
            picked = Some(i == 0);
        }
        let painter = ui.painter();
        if selected {
            if enabled {
                soft_shadow(
                    painter,
                    *r,
                    (H_SEG - pad * 2.0) * 0.5,
                    Vec2::new(0.0, 2.0),
                    10.0,
                    p.glow,
                );
                painter.rect_filled(*r, (H_SEG - pad * 2.0) * 0.5, p.accent);
            } else {
                painter.rect_filled(*r, (H_SEG - pad * 2.0) * 0.5, p.raised);
            }
        } else if enabled && resp.hovered() {
            painter.rect_filled(*r, (H_SEG - pad * 2.0) * 0.5, p.hover);
        } else {
            // Unselected pill keeps its own raised surface so both halves
            // carry equal visual mass; neither reads as dead track.
            painter.rect_filled(*r, (H_SEG - pad * 2.0) * 0.5, p.raised);
            painter.rect_stroke(
                *r,
                (H_SEG - pad * 2.0) * 0.5,
                Stroke::new(1.0_f32, p.border),
            );
        }
        focus_ring(painter, *r, (H_SEG - pad * 2.0) * 0.5, resp.has_focus(), p);
        let (fg, sub_fg) = if selected && enabled {
            (p.on_accent, p.on_accent.gamma_multiply(0.82))
        } else if selected {
            (p.faint, p.faint)
        } else {
            (p.text, p.dim)
        };
        // Icon chip + label over sublabel, measured as one group and
        // centred optically in the pill (chip 36, gap 12, text block).
        let label_font = font_id(F::Sb, 15.0);
        let sub_font = font_id(F::Reg, 11.5);
        let text_w =
            text_width(ui, label, label_font.clone()).max(text_width(ui, sub, sub_font.clone()));
        let chip_d = 36.0;
        let group_w = chip_d + G3 + text_w;
        let gx = r.center().x - group_w * 0.5;
        let chip_c = Pos2::new(gx + chip_d * 0.5, r.center().y);
        if selected && enabled {
            painter.circle_filled(chip_c, chip_d * 0.5, p.on_accent.gamma_multiply(0.16));
        } else {
            painter.circle_filled(chip_c, chip_d * 0.5, p.inset);
            painter.circle_stroke(chip_c, chip_d * 0.5, Stroke::new(1.0_f32, p.border));
        }
        let glyph_fg = if selected { fg } else { p.accent_text };
        paint_centered(painter, chip_c, glyph, icon_font(19.0), glyph_fg);
        paint_left_centered(
            painter,
            gx + chip_d + G3,
            r.center().y - 9.0,
            label,
            label_font,
            fg,
        );
        paint_left_centered(
            painter,
            gx + chip_d + G3,
            r.center().y + 10.0,
            sub,
            sub_font,
            sub_fg,
        );
        if enabled && resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
    }
    picked
}

/// Giant APPLY button. While `busy_fraction` is Some, the button becomes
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
        inset_surface(painter, rect, rounding, p, p.inset, p.inset_border);
        if f > 0.0 {
            let fill = Rect::from_min_size(
                rect.min,
                Vec2::new((rect.width() * f).max(H_APPLY), rect.height()),
            );
            let clipped = painter.with_clip_rect(rect);
            clipped.rect_filled(fill, rounding, p.selected_bg);
            clipped.rect_stroke(fill, rounding, Stroke::new(1.0_f32, p.reactor_dim));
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
    if enabled {
        soft_shadow(painter, rect, rounding, Vec2::new(0.0, 3.0), 14.0, p.glow);
    }
    painter.rect_filled(rect, rounding, fill);
    painter.rect_stroke(
        rect,
        rounding,
        Stroke::new(1.0_f32, if enabled { p.accent_pressed } else { p.border }),
    );
    focus_ring(painter, rect, rounding, resp.has_focus(), p);
    let fg = if enabled { p.on_accent } else { p.faint };
    if enabled {
        // Label + arrow measured and centred as one group.
        let label_font = font_id(F::Sb, 19.0);
        let arrow = "\u{e06c}"; // Phosphor arrow-right
        let label_w = text_width(ui, label, label_font.clone());
        let arrow_w = text_width(ui, arrow, icon_font(20.0));
        let group_w = label_w + G3 + arrow_w;
        let gx = rect.center().x - group_w * 0.5;
        paint_left_centered(painter, gx, rect.center().y, label, label_font, fg);
        paint_centered(
            painter,
            Pos2::new(gx + label_w + G3 + arrow_w * 0.5, rect.center().y),
            arrow,
            icon_font(20.0),
            fg,
        );
    } else {
        paint_centered(painter, rect.center(), label, font_id(F::Sb, 19.0), fg);
    }
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// Live graph: grid, glow line, soft fill under. `points` are (x 0..1,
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
        mesh.colored_vertex(*pos, p.glow.gamma_multiply(0.35));
        mesh.colored_vertex(Pos2::new(pos.x, rect.bottom()), p.glow.gamma_multiply(0.02));
        if i > 0 {
            let b = (i as u32) * 2;
            mesh.add_triangle(b - 2, b - 1, b);
            mesh.add_triangle(b - 1, b + 1, b);
        }
    }
    painter.add(Shape::mesh(mesh));
    painter.add(Shape::line(
        pts.clone(),
        Stroke::new(5.0_f32, p.glow.gamma_multiply(0.4)),
    ));
    painter.add(Shape::line(pts.clone(), Stroke::new(2.0_f32, p.reactor)));
    if let Some(last) = pts.last() {
        painter.circle_filled(*last, 7.0, p.glow.gamma_multiply(0.55));
        painter.circle_filled(*last, 3.5, p.reactor);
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
            for glass in [false, true] {
                let p = palette(kind, glass);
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
                            "{kind:?} glass={glass} {token} on {name}: {ratio:.2}:1 < 4.5:1"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn button_labels_meet_wcag_aa() {
        for kind in [ThemeKind::Dark, ThemeKind::Light] {
            let p = palette(kind, false);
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
            for glass in [false, true] {
                let p = palette(kind, glass);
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
                    assert!(
                        ratio >= 4.5,
                        "{kind:?} glass={glass} pill {name}: {ratio:.2}:1 < 4.5:1"
                    );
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
            H_SEG,
            H_PROGRESS,
            PAD_CARD,
            PAD_INSET,
            SIDEBAR_W,
            SCROLL_GUTTER,
            H_HERO,
            H_GAUGE_CARD,
            H_GRAPH_CARD,
            RING_MAX,
            GAUGE_ARC,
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
    fn glass_and_opaque_palettes_share_geometry() {
        for kind in [ThemeKind::Dark, ThemeKind::Light] {
            let g = palette(kind, true);
            let o = palette(kind, false);
            assert_eq!(g.base_solid, o.base_solid);
            assert!(g.base.a() < 255, "glass base must be translucent");
            assert_eq!(o.base.a(), 255, "opaque base must be solid");
            assert!(o.opaque && !g.opaque);
        }
    }
    #[test]
    fn arc_points_clamp_and_stay_on_circle() {
        assert!(arc_points(Pos2::ZERO, 100.0, 0.0, 3.0, 0.0).is_empty());
        assert!(arc_points(Pos2::ZERO, 100.0, 0.0, 3.0, f32::NAN).is_empty());
        let pts = arc_points(Pos2::new(50.0, 50.0), 40.0, 0.0, std::f32::consts::TAU, 2.0);
        assert!(pts.len() > 100);
        for pt in &pts {
            let d = ((pt.x - 50.0).powi(2) + (pt.y - 50.0).powi(2)).sqrt();
            assert!((d - 40.0).abs() < 0.01, "point off circle: {d}");
        }
        let half = arc_points(Pos2::ZERO, 10.0, 0.0, std::f32::consts::PI, 0.5);
        let last = half.last().unwrap();
        assert!(last.x.abs() < 0.01 && (last.y - 10.0).abs() < 0.01);
    }

    #[test]
    fn on_accent_meets_aa_on_accent_fills() {
        for kind in [ThemeKind::Dark, ThemeKind::Light] {
            let p = palette(kind, false);
            for bg in [p.accent, p.accent_hover, p.accent_pressed] {
                let ratio = contrast(p.on_accent, bg);
                assert!(ratio >= 4.5, "{kind:?} on_accent {ratio:.2} < 4.5");
            }
            // Reactor cyan is decoration; accent_text carries the words.
            let card = over(p.card, p.base_solid);
            assert!(contrast(p.accent_text, card) >= 4.5);
        }
    }
}
