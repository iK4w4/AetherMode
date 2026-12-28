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
    Rounding, Sense, Stroke, Ui, Vec2, WidgetInfo, WidgetType,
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
#[cfg(test)]
pub const H_ROW: f32 = 40.0;
pub const H_NAV: f32 = 40.0;
pub const H_APPLY: f32 = 56.0;
pub const H_CHIP: f32 = 28.0;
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

/// What one key press does to a focused slider, following the standard
/// slider keyboard pattern: Right/Up raise by one step, Left/Down lower
/// by one step, Shift makes the step ten, Page Up/Page Down move by a
/// tenth of the range (at least five, so a wide timer or refresh range
/// does not take hundreds of presses), Home and End go to the ends.
/// Any other key is not the slider's. The result is always inside the
/// range, so no key can push a value past its bound.
pub fn slider_key_value(value: u32, lo: u32, hi: u32, key: egui::Key, shift: bool) -> Option<u32> {
    let value = value.clamp(lo, hi);
    let step = if shift { 10 } else { 1 };
    let page = ((hi.saturating_sub(lo)) / 10).max(5);
    let new = match key {
        egui::Key::ArrowRight | egui::Key::ArrowUp => value.saturating_add(step),
        egui::Key::ArrowLeft | egui::Key::ArrowDown => value.saturating_sub(step),
        egui::Key::PageUp => value.saturating_add(page),
        egui::Key::PageDown => value.saturating_sub(page),
        egui::Key::Home => lo,
        egui::Key::End => hi,
        _ => return None,
    };
    Some(new.clamp(lo, hi))
}

/// Hand-painted slider: inset track, accent fill, raised knob. Click or drag
/// anywhere on the track to set the value; when focused, the standard
/// slider keys step it (see `slider_key_value`).
/// Returns true when the value changed.
pub fn slider(
    ui: &mut Ui,
    p: &Palette,
    id: &str,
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
    let (rect, mut resp) = ui.allocate_exact_size(Vec2::new(width, 24.0), sense);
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
            // Claim the arrow keys for the slider: without the focus
            // lock, egui also treats each arrow press as spatial focus
            // navigation, so one press stepped the value and threw
            // focus to a neighbouring control. Tab still moves on and
            // Esc still surrenders focus, as everywhere else.
            ui.ctx().memory_mut(|m| {
                m.set_focus_lock_filter(
                    resp.id,
                    egui::EventFilter {
                        horizontal_arrows: true,
                        vertical_arrows: true,
                        ..Default::default()
                    },
                );
            });
            // Ctrl/Alt+arrows belong to the app/OS, not the slider.
            if ui.input(|i| i.modifiers.ctrl || i.modifiers.alt) {
                // fall through to painting only
            } else {
                let shift = ui.input(|i| i.modifiers.shift);
                for key in [
                    egui::Key::ArrowRight,
                    egui::Key::ArrowUp,
                    egui::Key::ArrowLeft,
                    egui::Key::ArrowDown,
                    egui::Key::PageUp,
                    egui::Key::PageDown,
                    egui::Key::Home,
                    egui::Key::End,
                ] {
                    if ui.input(|i| i.key_pressed(key)) {
                        if let Some(new) = slider_key_value(*value, lo, hi, key, shift) {
                            if new != *value {
                                *value = new;
                                changed = true;
                            }
                        }
                    }
                }
            }
        }
    }
    scroll_focus_into_view(&resp);
    if changed {
        resp.mark_changed();
    }
    resp.widget_info(|| WidgetInfo::slider(enabled, *value as f64, format!("{id}, {lo} to {hi}")));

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

// ------------------------------------------------------- atom grid
/// Balanced-cards atom grid (Settings): every card, row and control
/// below derives from these constants, so both columns share one
/// geometry at any window width. Page padding insets the content,
/// the gutter separates the two equal columns, cards pad by CARD_PAD
/// and stack CARD_GAP apart, and every settings row is ROW_H tall
/// with its label in a fixed LABEL_W column, its control in the
/// flexible middle and its value in a fixed VALUE_W column, all on
/// one centre line. Nothing is sized by its text, so nothing can
/// drift, truncate or push a column edge.
pub const PAGE_PAD: f32 = 24.0;
pub const GUTTER: f32 = 16.0;
pub const CARD_PAD: f32 = PAD_CARD;
pub const CARD_GAP: f32 = 16.0;
pub const ROW_H: f32 = 40.0;
pub const LABEL_W: f32 = 184.0;
pub const VALUE_W: f32 = 64.0;
pub const CONTROL_H: f32 = H_CTRL;
/// Switch rows carry a title plus one short description line, so
/// they are two text lines tall; a description that wraps at a
/// narrow width grows the row by whole lines, never clips.
pub const SWITCH_ROW_H: f32 = 48.0;
/// Card header block: title row plus the gap to the first row.
/// Every card header is exactly this tall, so first rows in both
/// columns start on the same line when cards top-align.
pub const CARD_HEADER_H: f32 = 52.0;
pub const CARD_HEADER_GAP: f32 = 12.0;
/// At-a-glance label column; values wrap in what is left.
pub const GLANCE_LABEL_W: f32 = 88.0;
/// Two settings columns need at least this content width; below it
/// the cards stack in reading order with the same row geometry.
pub const TWO_COL_MIN_W: f32 = 980.0;

/// Width of one of two equal columns inside `content_w`: the gutter
/// comes out first, the rest splits exactly in half, so the left
/// column's right edge and the right column's left edge are always
/// GUTTER apart and both outer edges stay flush with the content.
pub fn settings_col_width(content_w: f32) -> f32 {
    ((content_w - GUTTER) * 0.5).max(0.0)
}

/// Width of one of two equal columns separated by a single explicit
/// G3 gap (Scan / About rows): two columns plus that one gap fill
/// `content_w` exactly. The row must zero its item_spacing: the
/// default G2 spacing also lands on both sides of the explicit
/// add_space(G3), which ran these rows 8 px past the right edge.
pub fn two_col_width(content_w: f32) -> f32 {
    ((content_w - G3) * 0.5).max(0.0)
}

/// Slider track width inside a card of inner width `inner_w`: label
/// column, gutter, track, gutter, value column. The track is the
/// only flexible part, so every track in both columns starts and
/// ends on the same two lines.
pub fn slider_track_width(inner_w: f32) -> f32 {
    (inner_w - LABEL_W - GUTTER - VALUE_W - GUTTER).max(0.0)
}

/// One segmented button width: the label column and gutter come
/// out, the remaining control span splits into `count` equal
/// buttons G2 apart, ending flush with the card's inner right edge
/// (the same edge switches and values end on).
pub fn segmented_btn_width(inner_w: f32, count: usize) -> f32 {
    let span = (inner_w - LABEL_W - GUTTER).max(0.0);
    let gaps = G2 * count.saturating_sub(1) as f32;
    ((span - gaps) / count.max(1) as f32).max(0.0)
}

/// Sidebar width and the reserved scrollbar gutter.
pub const SIDEBAR_W: f32 = 208.0;
pub const SCROLL_GUTTER: f32 = 16.0;

/// Dashboard card geometry, all on the 4 px grid.
pub const H_STAT_CARD: f32 = 124.0;
pub const H_GRAPH_CARD: f32 = 252.0;
/// Stat card rows inside the padding: label, value, sub line, then the
/// full-width bar flush with the inner bottom. Every card in the row
/// shares these offsets, so labels, values, sub lines and bars each
/// read on one straight line, and every bar has the same scale.
pub const STAT_LABEL_CY: f32 = 8.0;
pub const STAT_VALUE_CY: f32 = 36.0;
pub const STAT_SUB_TOP: f32 = 52.0;

/// The stat bar: the whole inner width, H_PROGRESS tall, bottom flush
/// with the inner rect. Full width in every card, so a percentage in
/// one card covers exactly as much bar as the same percentage in
/// another, at any window width.
pub fn stat_bar_rect(inner: Rect) -> Rect {
    Rect::from_min_max(
        Pos2::new(inner.left(), inner.bottom() - H_PROGRESS),
        inner.max,
    )
}
/// Hardware tile geometry: icon row, value, then the detail line(s).
/// The detail starts at this offset inside the tile padding, so every
/// tile in a row shares one baseline grid whatever its text length.
pub const HW_TILE_DETAIL_TOP: f32 = 72.0;
/// Hardware tile value centre, inside the tile padding.
pub const HW_TILE_VALUE_CY: f32 = 52.0;

/// Exact height of one hardware tile: padding, icon row, value, the
/// measured detail height, and the chip row when the tile has chips.
/// Rounded up to the 4 px grid, so a row of tiles is as tall as its
/// tallest tile and no taller: no cut-off detail, no dead space.
pub fn hardware_tile_height(detail_h: f32, has_chips: bool) -> f32 {
    let chips_h = if has_chips { G2 + H_PILL } else { 0.0 };
    let h = PAD_CARD * 2.0 + HW_TILE_DETAIL_TOP + detail_h.max(0.0) + chips_h;
    (h / G1).ceil() * G1
}
/// Verified-values table row height; card heights snap to whole rows.
pub const H_TABLE_ROW: f32 = 24.0;
/// Rows shown before the expand toggle; keeps graph and table one height.
pub const TABLE_ROWS_SHOWN: usize = 5;
/// Diagnostics problem list: every severity chip is this wide, whatever
/// the word (ERROR/WARN/INFO), so findings, evidence and next steps all
/// start on one straight text column and the list scans top to bottom.
pub const W_SEVERITY_CHIP: f32 = 72.0;

/// Text column width beside the fixed severity chip: the row minus the
/// chip and one G3 gap. Never negative, so a very narrow card wraps the
/// text instead of pushing it past the card edge.
pub fn problem_text_width(row_w: f32) -> f32 {
    (row_w - W_SEVERITY_CHIP - G3).max(0.0)
}

/// Log toolbar: two deliberate rows, never a wrapped one. Row one is
/// the filter box plus the level chips, row two is Follow and Copy on
/// the left with Clear alone at the right edge, away from the safe
/// actions. Every control in a row is this tall and dead-centred, so
/// the rows read as two straight lines at any window width.
pub const H_LOG_TOOLBAR_ROW: f32 = 32.0;
/// Copy and Clear share one exact width, so the action row has no
/// ragged button edges and Clear ends flush with the row.
pub const W_LOG_ACTION: f32 = 96.0;

/// Filter box width in toolbar row one: the row minus the level chips
/// (their widths and the gaps between them) and the divider group
/// between box and chips (G3, the 1 px divider, G3). The box takes
/// exactly what is left, so the chips end flush with the row and the
/// log card below. Never negative on a very narrow row.
pub fn log_filter_width(row_w: f32, chips_w: f32) -> f32 {
    (row_w - chips_w - G3 * 2.0 - 1.0).max(0.0)
}

/// Flexible space in toolbar row two between the left group (Follow,
/// divider, Copy, gaps included) and Clear at the right edge. Clear
/// stays flush right and apart from Copy however wide the window is;
/// the space only ever grows, never goes negative.
pub fn log_actions_spacer(row_w: f32, left_w: f32) -> f32 {
    (row_w - left_w - W_LOG_ACTION).max(0.0)
}

/// Check lists (About mode and safety cards, dashboard manual checks):
/// the check sits dead-centred in this fixed column and every text
/// starts on the same line after one G2 gap, so a wrapped second line
/// hangs under the text, never under the check. Rows are one exact
/// height for their measured text, one G2 apart, with no trailing
/// space after the last row.
pub const W_CHECK_ICON: f32 = 20.0;

/// Text column width beside the fixed check column. Never negative, so
/// a very narrow card wraps the text instead of pushing it past the
/// card edge.
pub fn check_text_width(row_w: f32) -> f32 {
    (row_w - W_CHECK_ICON - G2).max(0.0)
}

/// Exact check-row height for measured text: at least the icon column,
/// rounded up to the 4 px grid, never down into the text.
pub fn check_row_height(text_h: f32) -> f32 {
    let h = text_h.max(W_CHECK_ICON);
    (h / G1).ceil() * G1
}

/// Release-notes text width inside the About Updates card: the card
/// inner width minus the notes box padding on both sides and the
/// reserved scrollbar gutter. This is the width bullets wrap at;
/// giving them the card width (or the box width) painted them past
/// the box, the card and the window edge.
pub fn notes_content_width(card_inner_w: f32) -> f32 {
    (card_inner_w - PAD_INSET * 2.0 - SCROLL_GUTTER).max(0.0)
}

/// Bullet text width beside the measured bullet glyph and one G2
/// gap, inside the notes content width. Wrapped lines hang under
/// the text, never under the bullet, and the text right edge ends
/// exactly on the notes content edge.
pub fn notes_bullet_text_width(content_w: f32, bullet_w: f32) -> f32 {
    (content_w - bullet_w - G2).max(0.0)
}

/// Log line text width: the log card inner width minus the reserved
/// scrollbar gutter, the row shrink on both sides, the time and
/// severity columns and the two gaps between the three columns.
/// Row height is measured at exactly this width, and the painted
/// row is the inner width minus the gutter, so text can never run
/// under the scrollbar handle.
pub fn log_text_width(inner_w: f32, time_w: f32, chip_w: f32) -> f32 {
    (inner_w - SCROLL_GUTTER - G2 * 2.0 - time_w - G2 - chip_w - G2).max(0.0)
}

/// Diagnostic preview text width: the preview inner width minus the
/// reserved scrollbar gutter, same rule as the log.
pub fn diag_text_width(inner_w: f32) -> f32 {
    (inner_w - SCROLL_GUTTER).max(0.0)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ThemeKind {
    Dark,
    Light,
}

/// What the user picked: follow the Windows app mode, or pin Dark or
/// Light. Existing state files only ever hold "dark" or "light", so an
/// upgrade keeps the exact theme already chosen; "system" appears only
/// when the user picks it. An unknown label falls back to Dark, the
/// long-standing default, never to a guessed system read.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ThemePreference {
    System,
    Dark,
    Light,
}

impl ThemePreference {
    pub const ALL: [ThemePreference; 3] = [
        ThemePreference::System,
        ThemePreference::Dark,
        ThemePreference::Light,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ThemePreference::System => "system",
            ThemePreference::Dark => "dark",
            ThemePreference::Light => "light",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            ThemePreference::System => "System",
            ThemePreference::Dark => "Dark",
            ThemePreference::Light => "Light",
        }
    }

    pub fn from_label(s: &str) -> ThemePreference {
        match s {
            "system" => ThemePreference::System,
            "light" => ThemePreference::Light,
            _ => ThemePreference::Dark,
        }
    }

    /// The palette to show. System follows the Windows app mode when it
    /// could be read (`Some(true)` = apps use light theme); an unread
    /// value falls back to Dark instead of guessing.
    pub fn resolve(self, apps_use_light: Option<bool>) -> ThemeKind {
        match self {
            ThemePreference::Dark => ThemeKind::Dark,
            ThemePreference::Light => ThemeKind::Light,
            ThemePreference::System => match apps_use_light {
                Some(true) => ThemeKind::Light,
                Some(false) | None => ThemeKind::Dark,
            },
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

/// Font family names are Arc<str> in egui; building one from a string
/// literal allocates on every call. Cache the four names once and
/// clone the Arc (atomic increment only) per text call.
fn family_name(slot: usize, name: &'static str) -> FontFamily {
    use std::sync::OnceLock;
    static NAMES: [OnceLock<std::sync::Arc<str>>; 4] = [
        OnceLock::new(),
        OnceLock::new(),
        OnceLock::new(),
        OnceLock::new(),
    ];
    FontFamily::Name(NAMES[slot].get_or_init(|| name.into()).clone())
}

pub fn font_id(kind: F, size: f32) -> FontId {
    match kind {
        F::Reg => FontId::new(size, family_name(0, "Inter")),
        F::Med => FontId::new(size, family_name(1, "Inter-Medium")),
        F::Sb => FontId::new(size, family_name(2, "Inter-SemiBold")),
        F::Mono => FontId::new(size, FontFamily::Monospace),
    }
}

pub fn rt(text: impl Into<String>, kind: F, size: f32, color: Color32) -> RichText {
    RichText::new(text.into())
        .font(font_id(kind, size))
        .color(color)
}

pub fn icon_rt(glyph: &str, _fill: bool, size: f32, color: Color32) -> RichText {
    RichText::new(glyph).font(icon_font(size)).color(color)
}

pub fn icon_font(size: f32) -> FontId {
    FontId::new(size, family_name(3, "Phosphor"))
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
pub fn apply_visuals(ctx: &egui::Context, p: &Palette, reduced_motion: bool) {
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
    // Windows Animation effects off: egui animated values land on
    // their end state in the same frame instead of travelling.
    style.animation_time = crate::core::animation_time_secs(reduced_motion);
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
    scroll.bar_outer_margin = 7.0; // 6+3+7 = SCROLL_GUTTER exactly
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

/// Big value that shrinks to its box instead of eliding, and
/// elides at the floor size when even that is too wide. Shrinking
/// alone painted a long value past the tile edge once the floor
/// size was reached.
#[allow(clippy::too_many_arguments)]
pub fn paint_shrunk_left(
    ui: &Ui,
    painter: &egui::Painter,
    x: f32,
    cy: f32,
    text: &str,
    base_size: f32,
    min_size: f32,
    max_w: f32,
    color: Color32,
) {
    if text.is_empty() || max_w <= 0.0 {
        return;
    }
    let vw = text_width(ui, text, font_id(F::Sb, base_size));
    let size = (base_size * (max_w / vw.max(1.0)).min(1.0)).max(min_size);
    if text_width(ui, text, font_id(F::Sb, size)) <= max_w {
        paint_left_centered(painter, x, cy, text, font_id(F::Sb, size), color);
    } else {
        paint_elided(
            painter,
            Rect::from_min_size(Pos2::new(x, cy - 12.0), Vec2::new(max_w, 24.0)),
            text,
            font_id(F::Sb, size),
            color,
            false,
        );
    }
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
        // Two-tone ring on the exact control: accent alone is invisible
        // on accent-filled controls (Apply, primary, selected, switch
        // on), where accent == ring colour. The inner contrasting line
        // (dark on dark theme, white on light) stays visible on both
        // accent fills and card grounds.
        painter.rect_stroke(
            rect.shrink(1.0),
            (rounding - 1.0).max(0.0),
            Stroke::new(2.0_f32, p.accent_ring),
        );
        let inner = if matches!(p.kind, ThemeKind::Dark) {
            Color32::WHITE
        } else {
            Color32::from_rgb(10, 30, 45)
        };
        painter.rect_stroke(
            rect.shrink(3.0),
            (rounding - 3.0).max(0.0),
            Stroke::new(1.0_f32, inner),
        );
    }
}

/// Keyboard focus must never land off-screen: when a control gains
/// focus by Tab/arrows, scroll it into view (egui ScrollArea has no
/// keyboard scrolling of its own).
pub fn scroll_focus_into_view(resp: &Response) {
    if resp.gained_focus() {
        resp.scroll_to_me(Some(egui::Align::Center));
    }
}

// ---------------------------------------------------------------- widgets
/// Unsaved-changes dot on a sidebar row: radius, and its centre exactly
/// one G3 inset from the row's right edge on the row centre line, so it
/// mirrors the icon inset on the left and never shifts the label.
pub const NAV_BADGE_R: f32 = 4.0;

pub fn nav_badge_center(rect: Rect) -> Pos2 {
    Pos2::new(rect.right() - G3 - NAV_BADGE_R, rect.center().y)
}

/// Sidebar navigation row: icon and label left-aligned on one centre line.
/// Selected is a flat tint; hover is a flat fill. No bar, no glow. The
/// badge dot marks unsaved work (warning) or a waiting update
/// (accent) on that page, visible from every page.
pub fn nav_row(
    ui: &mut Ui,
    p: &Palette,
    glyph: &str,
    label: &str,
    selected: bool,
    badge: Option<Color32>,
    badge_text: Option<&str>,
) -> Response {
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
    if let Some(color) = badge {
        painter.circle_filled(nav_badge_center(rect), NAV_BADGE_R, color);
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    scroll_focus_into_view(&resp);
    // The badge dot is colour only on screen; its meaning (unsaved
    // changes, update waiting) must ride the accessible name too,
    // not only the hover tooltip a screen reader never sees.
    let info_label = match badge_text {
        Some(text) => format!("{label}, {text}"),
        None => label.to_string(),
    };
    resp.widget_info(|| {
        WidgetInfo::selected(WidgetType::SelectableLabel, true, selected, &info_label)
    });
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

/// Scale RGB only, alpha stays opaque (gamma_multiply scales alpha too).
pub fn opaque_scale(c: Color32, f: f32) -> Color32 {
    let [r, g, b, _] = c.to_array();
    let s = |v: u8| ((v as f32 * f).round()).clamp(0.0, 255.0) as u8;
    Color32::from_rgb(s(r), s(g), s(b))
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
    button_icon_impl(
        ui, p, kind, None, label, label, width, height, enabled, None,
    )
}

/// One choice in a pick-one group (theme, segmented setting, preset,
/// per-app GPU). The picked choice is filled on screen, so its
/// selected state is exposed to screen readers too; a plain button
/// name left the current choice invisible without sight.
#[allow(clippy::too_many_arguments)]
pub fn button_choice(
    ui: &mut Ui,
    p: &Palette,
    label: &str,
    info_label: &str,
    width: f32,
    height: f32,
    enabled: bool,
    selected: bool,
) -> Response {
    let kind = if selected {
        BtnKind::Primary
    } else {
        BtnKind::Secondary
    };
    button_icon_impl(
        ui,
        p,
        kind,
        None,
        label,
        info_label,
        width,
        height,
        enabled,
        Some(selected),
    )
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
    button_icon_impl(
        ui, p, kind, glyph, label, label, width, height, enabled, None,
    )
}

#[allow(clippy::too_many_arguments)]
fn button_icon_impl(
    ui: &mut Ui,
    p: &Palette,
    kind: BtnKind,
    glyph: Option<&str>,
    label: &str,
    info_label: &str,
    width: f32,
    height: f32,
    enabled: bool,
    selected: Option<bool>,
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
            // Opaque darkened red: gamma_multiply also scales alpha,
            // which composited over the card and dropped the white
            // label below WCAG AA in hover/pressed states.
            let base = opaque_scale(p.danger, 0.65);
            let f = if !enabled {
                p.inset
            } else if down {
                opaque_scale(base, 0.85)
            } else if hovered {
                opaque_scale(base, 1.10)
            } else {
                base
            };
            (
                f,
                if enabled { Color32::WHITE } else { p.faint },
                if enabled {
                    opaque_scale(p.danger, 0.7)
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
    // Fixed-width button too narrow for its label: elide inside
    // the button (icon only when it still leaves room for text)
    // instead of painting the label past both button edges.
    if total > rect.width() {
        let show_glyph = glyph.is_some() && rect.width() > glyph_w + G2 + G4;
        let text_x = if show_glyph {
            rect.left() + G2 + glyph_w + G2
        } else {
            rect.left() + G2
        };
        if show_glyph {
            if let Some(g) = glyph {
                paint_centered(
                    painter,
                    Pos2::new(rect.left() + G2 + glyph_w * 0.5, cy),
                    g,
                    icon_font(16.0),
                    fg,
                );
            }
        }
        paint_elided(
            painter,
            Rect::from_min_max(
                Pos2::new(text_x, rect.top()),
                Pos2::new(rect.right() - G2, rect.bottom()),
            ),
            label,
            label_font,
            fg,
            false,
        );
    } else {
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
    }
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    scroll_focus_into_view(&resp);
    match selected {
        Some(selected) => resp.widget_info(|| {
            WidgetInfo::selected(WidgetType::RadioButton, enabled, selected, info_label)
        }),
        None => resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, label)),
    }
    resp
}

/// Square icon-only button, used by the log toolbar and the window header.
pub fn icon_button(
    ui: &mut Ui,
    p: &Palette,
    kind: BtnKind,
    glyph: &str,
    label: &str,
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
        BtnKind::Ghost => (
            // Bare until hover/down, like the labelled ghost button:
            // the old fall-through painted a raised box always.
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
    scroll_focus_into_view(&resp);
    // Icon only on screen: without this the button had no
    // accessible name at all, only a hover tooltip.
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, label));
    resp
}

/// Switch with an animated knob. The track is inset when off and accent when
/// on, so the state reads from shape as well as colour.
pub fn switch(
    ui: &mut Ui,
    p: &Palette,
    id: &str,
    label: &str,
    on: &mut bool,
    enabled: bool,
    reduced_motion: bool,
) -> bool {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, mut resp) = ui.allocate_exact_size(Vec2::new(W_SWITCH, H_SWITCH), sense);
    let mut changed = false;
    if enabled && resp.clicked() {
        *on = !*on;
        changed = true;
    }
    let t = crate::core::switch_position(
        *on,
        ui.ctx().animate_bool(egui::Id::new(id), *on),
        reduced_motion,
    );
    scroll_focus_into_view(&resp);
    if changed {
        resp.mark_changed();
    }
    resp.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, enabled, *on, label));
    paint_switch(ui.painter(), rect, p, t, enabled, resp.has_focus());
    if enabled && resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    changed
}

/// Busy spinner that respects reduced motion. egui's Spinner
/// requests a repaint every frame, so with Windows animation
/// effects off it still spun at vsync; reduced motion gets a
/// static ring in the same box and requests no repaint at all.
/// The label beside it carries the meaning either way.
pub fn spinner(ui: &mut Ui, p: &Palette, size: f32, reduced_motion: bool) {
    if !reduced_motion {
        ui.add(egui::Spinner::new().color(p.accent).size(size));
        return;
    }
    let (rect, _) = ui.allocate_exact_size(egui::vec2(size, size), Sense::hover());
    let painter = ui.painter();
    painter.circle_stroke(
        rect.center(),
        size * 0.5 - 2.0,
        Stroke::new(2.0_f32, p.border),
    );
    painter.circle_filled(Pos2::new(rect.center().x, rect.top() + 2.0), 2.0, p.accent);
}

/// Neutral chip for header facts: flat card ground, dim text, hairline.
pub fn chip(ui: &mut Ui, p: &Palette, glyph: Option<&str>, text: &str) -> Response {
    let font = font_id(F::Med, 12.0);
    let text_w = text_width(ui, text, font.clone());
    let glyph_w = glyph
        .map(|g| text_width(ui, g, icon_font(14.0)))
        .unwrap_or(0.0);
    let icon_w = if glyph.is_some() { glyph_w + G2 } else { 0.0 };
    let w = (text_w + icon_w + G3 * 2.0).min(ui.available_width().max(0.0));
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, H_CHIP), Sense::hover());
    let resp = resp.on_hover_text(text);
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, text));
    let painter = ui.painter();
    inset_surface(painter, rect, H_CHIP * 0.5, p, p.card, p.border);
    let start_x = rect.left() + G3;
    // Glyph only when the capped chip still leaves room for text;
    // otherwise the glyph painted past the chip's right edge.
    if let Some(g) = glyph.filter(|_| rect.width() > glyph_w + G2 + G3 * 2.0) {
        paint_centered(
            painter,
            Pos2::new(start_x + glyph_w * 0.5, rect.center().y),
            g,
            icon_font(14.0),
            p.dim,
        );
        paint_elided(
            painter,
            Rect::from_min_max(
                Pos2::new(start_x + glyph_w + G2, rect.top()),
                Pos2::new(rect.right() - G3, rect.bottom()),
            ),
            text,
            font,
            p.dim,
            false,
        );
    } else if glyph.is_none() && text_w + G3 * 2.0 <= rect.width() {
        paint_centered(painter, rect.center(), text, font, p.dim);
    } else {
        paint_elided(
            painter,
            rect.shrink2(Vec2::new(G3, 0.0)),
            text,
            font,
            p.dim,
            false,
        );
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
    chip_tone_sized(ui, p, glyph, text, fg, None)
}

/// Tone chip at an exact width, text dead-centred. For list columns
/// where every chip must line up whatever word it carries.
pub fn chip_tone_fixed(ui: &mut Ui, p: &Palette, text: &str, fg: Color32, width: f32) -> Response {
    chip_tone_sized(ui, p, None, text, fg, Some(width))
}

fn chip_tone_sized(
    ui: &mut Ui,
    p: &Palette,
    glyph: Option<&str>,
    text: &str,
    fg: Color32,
    fixed_w: Option<f32>,
) -> Response {
    let font = font_id(F::Med, 12.0);
    let text_w = text_width(ui, text, font.clone());
    let glyph_w = glyph
        .map(|g| text_width(ui, g, icon_font(14.0)))
        .unwrap_or(0.0);
    let icon_w = if glyph.is_some() { glyph_w + G2 } else { 0.0 };
    let w = fixed_w
        .unwrap_or(text_w + icon_w + G3 * 2.0)
        .min(ui.available_width().max(0.0));
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, H_CHIP), Sense::hover());
    let resp = resp.on_hover_text(text);
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, text));
    let painter = ui.painter();
    painter.rect_filled(rect, H_CHIP * 0.5, tint(p, fg));
    painter.rect_stroke(
        rect,
        H_CHIP * 0.5,
        Stroke::new(1.0_f32, fg.gamma_multiply(0.4)),
    );
    let start_x = rect.left() + G3;
    // Glyph only when the capped chip still leaves room for text;
    // otherwise the glyph painted past the chip's right edge.
    if let Some(g) = glyph.filter(|_| rect.width() > glyph_w + G2 + G3 * 2.0) {
        paint_centered(
            painter,
            Pos2::new(start_x + glyph_w * 0.5, rect.center().y),
            g,
            icon_font(14.0),
            fg,
        );
        paint_elided(
            painter,
            Rect::from_min_max(
                Pos2::new(start_x + glyph_w + G2, rect.top()),
                Pos2::new(rect.right() - G3, rect.bottom()),
            ),
            text,
            font,
            fg,
            false,
        );
    } else if glyph.is_none() && text_w + G3 * 2.0 <= rect.width() {
        paint_centered(painter, rect.center(), text, font, fg);
    } else {
        paint_elided(
            painter,
            rect.shrink2(Vec2::new(G3, 0.0)),
            text,
            font,
            fg,
            false,
        );
    }
    resp
}

/// Card title row: icon chip, big title, one short muted line under it.
/// The skim hierarchy every page shares: title first, detail second.
pub fn card_title(ui: &mut Ui, p: &Palette, glyph: &str, title: &str, sub: &str) {
    let width = ui.available_width();
    let h = if sub.is_empty() { 36.0 } else { CARD_HEADER_H };
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, h), Sense::hover());
    let painter = ui.painter();
    let chip = Rect::from_min_size(
        Pos2::new(rect.left(), rect.top() + (h - 36.0) / 2.0),
        Vec2::splat(36.0),
    );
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
    let text_top = rect.top() + if sub.is_empty() { 6.0 } else { 2.0 };
    paint_elided(
        painter,
        Rect::from_min_size(Pos2::new(text_x, text_top), Vec2::new(text_w, 24.0)),
        title,
        font_id(F::Sb, 17.0),
        p.text,
        false,
    );
    if !sub.is_empty() {
        paint_elided(
            painter,
            Rect::from_min_size(Pos2::new(text_x, text_top + 24.0), Vec2::new(text_w, 24.0)),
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
    let y = rect.center().y - galley.mesh_bounds.center().y;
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

/// Exact rect for a centred wrapped line: `width` wide and `height`
/// tall around `center`, never negative. The caller passes the box it
/// must stay inside (a plot, a card), so the text wraps inside that
/// box instead of painting past its edges at narrow widths.
pub fn centered_wrapped_rect(center: Pos2, width: f32, height: f32) -> Rect {
    Rect::from_center_size(center, Vec2::new(width.max(0.0), height.max(0.0)))
}

/// Paint text centred inside `rect`, wrapped to at most `max_rows`
/// lines and elided only past the last row. For the one short centred
/// sentence in an empty state: `paint_centered` never wraps, so a
/// sentence wider than its box painted past both edges.
pub fn paint_centered_wrapped(
    painter: &egui::Painter,
    rect: Rect,
    text: &str,
    font: FontId,
    color: Color32,
    max_rows: usize,
) {
    if text.is_empty() || rect.width() <= 0.0 || rect.height() <= 0.0 || max_rows == 0 {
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
    job.halign = egui::Align::Center;
    job.wrap = egui::text::TextWrapping {
        max_width: rect.width(),
        max_rows,
        break_anywhere: false,
        overflow_character: Some('…'),
    };
    let galley = painter.layout_job(job);
    // egui centre alignment centres each row around x = 0, not
    // inside the wrap width, so the galley origin is the rect's
    // centre x; rows paint from the rect's top, like the other
    // wrapped painters, so the reserved box is exactly where the
    // lines land. (Both offsets were caught in Wine proof renders.)
    let pos = Pos2::new(rect.center().x, rect.top());
    painter.with_clip_rect(rect).galley(pos, galley, color);
}

/// Flat card: fill, 1 px border, 12 px radius, PAD_CARD padding on all
/// four sides, full available width.
pub fn card<R>(ui: &mut Ui, p: &Palette, add: impl FnOnce(&mut Ui) -> R) -> R {
    let width = ui.available_width();
    let inner = (width - CARD_PAD * 2.0).max(0.0);
    let resp = egui::Frame::none()
        .fill(p.card)
        .stroke(Stroke::new(1.0_f32, p.border))
        .rounding(R_CARD)
        .inner_margin(Margin::same(CARD_PAD))
        .shadow(Shadow::NONE)
        .show(ui, |ui| {
            ui.set_min_width(inner);
            ui.set_max_width(inner);
            add(ui)
        });
    resp.inner
}

/// Same card, also returning its rendered height so a two-card row
/// can pad the shorter card to match the taller next frame.
pub fn card_measured<R>(ui: &mut Ui, p: &Palette, add: impl FnOnce(&mut Ui) -> R) -> (R, f32) {
    let width = ui.available_width();
    let inner = (width - CARD_PAD * 2.0).max(0.0);
    let resp = egui::Frame::none()
        .fill(p.card)
        .stroke(Stroke::new(1.0_f32, p.border))
        .rounding(R_CARD)
        .inner_margin(Margin::same(CARD_PAD))
        .shadow(Shadow::NONE)
        .show(ui, |ui| {
            ui.set_min_width(inner);
            ui.set_max_width(inner);
            add(ui)
        });
    (resp.inner, resp.response.rect.height())
}

/// Flat progress track with a flat fill.
pub fn progress_bar(ui: &mut Ui, p: &Palette, frac: f32, color: Color32) {
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, H_PROGRESS), Sense::hover());
    let pct = (frac.clamp(0.0, 1.0) * 100.0).round() as u32;
    resp.widget_info(|| {
        WidgetInfo::labeled(
            WidgetType::ProgressIndicator,
            true,
            format!("Progress {pct}%"),
        )
    });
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
        // Elide a long step label inside the button: centred paint
        // with a clip cut both ends off mid-word at narrow widths.
        let text_rect = rect.shrink2(Vec2::new(G3, 0.0));
        if text_width(ui, &text, font_id(F::Sb, 15.0)) > text_rect.width() {
            paint_elided(
                painter,
                text_rect,
                &text,
                font_id(F::Sb, 15.0),
                p.text,
                false,
            );
        } else {
            paint_centered(painter, rect.center(), &text, font_id(F::Sb, 15.0), p.text);
        }
        resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, false, &text));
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
    let text_rect = rect.shrink2(Vec2::new(G3, 0.0));
    if text_width(ui, label, font_id(F::Sb, 16.0)) > text_rect.width() {
        paint_elided(painter, text_rect, label, font_id(F::Sb, 16.0), fg, false);
    } else {
        paint_centered(painter, rect.center(), label, font_id(F::Sb, 16.0), fg);
    }
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    scroll_focus_into_view(&resp);
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, label));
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
    let last = pts.last().copied();
    painter.add(Shape::line(pts, Stroke::new(2.0_f32, p.accent)));
    if let Some(last) = last {
        painter.circle_filled(last, 3.5, p.accent);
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
    fn slider_keys_follow_the_standard_pattern() {
        use egui::Key;
        // Arrows step by one in both orientations, Shift by ten.
        assert_eq!(
            slider_key_value(50, 10, 100, Key::ArrowRight, false),
            Some(51)
        );
        assert_eq!(slider_key_value(50, 10, 100, Key::ArrowUp, false), Some(51));
        assert_eq!(
            slider_key_value(50, 10, 100, Key::ArrowLeft, false),
            Some(49)
        );
        assert_eq!(
            slider_key_value(50, 10, 100, Key::ArrowDown, false),
            Some(49)
        );
        assert_eq!(
            slider_key_value(50, 10, 100, Key::ArrowRight, true),
            Some(60)
        );
        assert_eq!(
            slider_key_value(50, 10, 100, Key::ArrowDown, true),
            Some(40)
        );
        // Page keys move a tenth of the range, at least five: the
        // 0-240 timer pages by 24, the 10-30 warning level by 5.
        assert_eq!(slider_key_value(0, 0, 240, Key::PageUp, false), Some(24));
        assert_eq!(
            slider_key_value(240, 0, 240, Key::PageDown, false),
            Some(216)
        );
        assert_eq!(slider_key_value(10, 10, 30, Key::PageUp, false), Some(15));
        // Home and End are the ends of the range.
        assert_eq!(slider_key_value(50, 10, 100, Key::Home, false), Some(10));
        assert_eq!(slider_key_value(50, 10, 100, Key::End, false), Some(100));
        // No key leaves the range, whatever the starting value.
        assert_eq!(
            slider_key_value(100, 10, 100, Key::ArrowRight, true),
            Some(100)
        );
        assert_eq!(
            slider_key_value(10, 10, 100, Key::PageDown, false),
            Some(10)
        );
        assert_eq!(
            slider_key_value(999, 10, 100, Key::ArrowLeft, false),
            Some(99)
        );
        // Other keys are not the slider's.
        assert_eq!(slider_key_value(50, 10, 100, Key::Tab, false), None);
        assert_eq!(slider_key_value(50, 10, 100, Key::Enter, false), None);
        assert_eq!(slider_key_value(50, 10, 100, Key::Escape, false), None);
    }

    #[test]
    fn centered_wrapped_rect_stays_exact() {
        // The graph collecting sentence at the narrowest side-by-side
        // plot: the box is exactly the plot width, centred on the
        // plot centre, two caption lines tall.
        let rect = centered_wrapped_rect(Pos2::new(200.0, 100.0), 292.0, 36.0);
        assert_eq!(rect.left(), 54.0);
        assert_eq!(rect.right(), 346.0);
        assert_eq!(rect.top(), 82.0);
        assert_eq!(rect.bottom(), 118.0);
        assert_eq!(rect.center(), Pos2::new(200.0, 100.0));
        // Degenerate sizes clamp to zero instead of inverting.
        let empty = centered_wrapped_rect(Pos2::new(10.0, 10.0), -5.0, -1.0);
        assert_eq!(empty.width(), 0.0);
        assert_eq!(empty.height(), 0.0);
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
                    opaque_scale(p.danger, 0.65),
                    Color32::WHITE,
                ),
                (
                    "danger filled hover",
                    opaque_scale(opaque_scale(p.danger, 0.65), 1.10),
                    Color32::WHITE,
                ),
                (
                    "danger filled pressed",
                    opaque_scale(opaque_scale(p.danger, 0.65), 0.85),
                    Color32::WHITE,
                ),
            ] {
                let ratio = contrast(fg, bg);
                assert_eq!(bg.a(), 255, "{kind:?} {name} must be opaque");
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
            PAGE_PAD,
            GUTTER,
            CARD_PAD,
            CARD_GAP,
            ROW_H,
            LABEL_W,
            VALUE_W,
            CONTROL_H,
            SWITCH_ROW_H,
            CARD_HEADER_H,
            CARD_HEADER_GAP,
            GLANCE_LABEL_W,
            SIDEBAR_W,
            SCROLL_GUTTER,
            H_STAT_CARD,
            H_GRAPH_CARD,
            STAT_LABEL_CY,
            STAT_VALUE_CY,
            STAT_SUB_TOP,
            HW_TILE_DETAIL_TOP,
            HW_TILE_VALUE_CY,
            R_CTRL,
            R_CARD,
            H_TABLE_ROW,
            W_SEVERITY_CHIP,
            H_LOG_TOOLBAR_ROW,
            W_LOG_ACTION,
            W_CHECK_ICON,
        ] {
            assert!(
                (v / G1).fract() == 0.0,
                "{v} is not a multiple of the {G1} px grid"
            );
        }
    }

    #[test]
    fn hardware_tile_height_is_exact_and_on_grid() {
        // One detail line, no chips: padding + head + one line.
        assert_eq!(hardware_tile_height(16.0, false), 128.0);
        // A second detail line adds exactly one line.
        assert_eq!(hardware_tile_height(32.0, false), 144.0);
        // Chips add the gap and the chip row, nothing else.
        assert_eq!(hardware_tile_height(16.0, true), 160.0);
        assert_eq!(hardware_tile_height(32.0, true), 176.0);
        // A measured height off the grid rounds up, never down into
        // the text, and stays on the grid.
        let h = hardware_tile_height(17.0, false);
        assert_eq!(h, 132.0);
        assert_eq!((h / G1).fract(), 0.0);
        // Empty detail still reserves the head, never collapses.
        assert!(hardware_tile_height(0.0, false) > HW_TILE_DETAIL_TOP);
    }

    #[test]
    fn stat_card_rows_and_bar_are_exact() {
        // Inner height: label, value, sub line, one gap, then the bar.
        let inner_h = H_STAT_CARD - PAD_CARD * 2.0;
        assert_eq!(inner_h, 84.0);
        assert_eq!(STAT_SUB_TOP + 16.0 + G2 + H_PROGRESS, inner_h);
        const { assert!(STAT_LABEL_CY < STAT_VALUE_CY && STAT_VALUE_CY < STAT_SUB_TOP) };
        // The bar spans the full inner width at any card width, sits
        // flush with the inner bottom, and never overlaps the sub line.
        for w in [120.0, 200.0, 360.0] {
            let inner = Rect::from_min_size(Pos2::new(20.0, 20.0), Vec2::new(w, inner_h));
            let bar = stat_bar_rect(inner);
            assert_eq!(bar.left(), inner.left());
            assert_eq!(bar.right(), inner.right());
            assert_eq!(bar.width(), w);
            assert_eq!(bar.height(), H_PROGRESS);
            assert_eq!(bar.bottom(), inner.bottom());
            assert_eq!(bar.top() - (inner.top() + STAT_SUB_TOP + 16.0), G2);
        }
    }

    #[test]
    fn problem_list_columns_are_exact() {
        // Chip column fixed, one G3 gap, text takes the rest exactly:
        // chip + gap + text = row width at card and narrow widths, so
        // every finding starts on the same column and nothing overflows.
        for row_w in [320.0, 660.0, 1040.0] {
            let text_w = problem_text_width(row_w);
            assert_eq!(W_SEVERITY_CHIP + G3 + text_w, row_w);
            assert!(text_w > 0.0);
        }
        // A row narrower than the column clamps to zero, never negative.
        assert_eq!(problem_text_width(40.0), 0.0);
        assert_eq!(problem_text_width(W_SEVERITY_CHIP + G3), 0.0);
    }

    #[test]
    fn log_toolbar_rows_are_exact() {
        // Row one at minimum-window and wide content widths: filter
        // box + divider group + chips = row width exactly, so chips
        // end flush right and nothing wraps or overflows. Chips here
        // are five natural widths plus their four gaps.
        for (row_w, chips_w) in [(684.0, 368.0), (1184.0, 368.0), (684.0, 440.0)] {
            let filter_w = log_filter_width(row_w, chips_w);
            assert_eq!(filter_w + G3 * 2.0 + 1.0 + chips_w, row_w);
            assert!(filter_w >= 160.0, "filter box stays usable at {row_w}");
        }
        // Row two: left group + spacer + Clear = row width exactly,
        // Clear flush right and apart from Copy at any width.
        for row_w in [684.0, 1184.0] {
            let left_w = 320.0;
            assert_eq!(
                left_w + log_actions_spacer(row_w, left_w) + W_LOG_ACTION,
                row_w
            );
            assert!(log_actions_spacer(row_w, left_w) >= G4);
        }
        // Rows narrower than their fixed parts clamp to zero, never
        // negative, so controls shrink instead of pushing past the edge.
        assert_eq!(log_filter_width(200.0, 368.0), 0.0);
        assert_eq!(log_actions_spacer(200.0, 320.0), 0.0);
        assert_eq!(H_LOG_TOOLBAR_ROW, 32.0);
    }

    #[test]
    fn check_list_geometry_is_exact() {
        // Text starts after the fixed check column and one gap, at any
        // row width; a narrow row clamps at zero instead of overflowing.
        assert_eq!(check_text_width(320.0), 292.0);
        assert_eq!(check_text_width(660.0), 632.0);
        assert_eq!(check_text_width(20.0), 0.0);
        // One line is the icon column tall; two lines round up to the
        // grid, never down into the text.
        assert_eq!(check_row_height(0.0), W_CHECK_ICON);
        assert_eq!(check_row_height(17.0), W_CHECK_ICON);
        assert_eq!(check_row_height(34.0), 36.0);
        assert_eq!(check_row_height(51.0), 52.0);
    }

    #[test]
    fn notes_log_and_diag_widths_are_exact() {
        // Release notes: card inner minus box padding and the
        // scrollbar gutter is the wrap width; bullet text beside
        // the glyph and one gap ends exactly on that edge. This
        // is the geometry the bullet overflow broke.
        for card_inner in [612.0, 1128.0, 1648.0] {
            let content = notes_content_width(card_inner);
            assert_eq!(content + PAD_INSET * 2.0 + SCROLL_GUTTER, card_inner);
            let bullet_w = 10.0;
            assert_eq!(
                bullet_w + G2 + notes_bullet_text_width(content, bullet_w),
                content
            );
        }
        assert_eq!(notes_content_width(20.0), 0.0);
        assert_eq!(notes_bullet_text_width(10.0, 10.0), 0.0);
        // Live log: gutter + row shrink + time + gap + chip + gap
        // + text = inner width exactly, so measured row heights
        // and painted rows share one right edge, clear of the
        // scrollbar handle.
        for inner in [644.0, 1144.0] {
            let text_w = log_text_width(inner, 40.0, 44.0);
            assert_eq!(
                SCROLL_GUTTER + G2 * 2.0 + 40.0 + G2 + 44.0 + G2 + text_w,
                inner
            );
        }
        assert_eq!(log_text_width(60.0, 40.0, 44.0), 0.0);
        // Diagnostic preview: text ends one gutter before the
        // inner edge, same rule as the log.
        for inner in [644.0, 1144.0] {
            assert_eq!(diag_text_width(inner) + SCROLL_GUTTER, inner);
        }
        assert_eq!(diag_text_width(8.0), 0.0);
    }

    #[test]
    fn nav_badge_dot_is_exact() {
        // Sidebar row at its real width: dot on the centre line, its
        // right edge exactly one G3 inset from the row edge, clear of
        // the label zone (label starts at G3 + 20 + G3).
        let row = Rect::from_min_size(Pos2::new(16.0, 100.0), Vec2::new(176.0, H_NAV));
        let c = nav_badge_center(row);
        assert_eq!(c.y, row.center().y);
        assert_eq!(c.x + NAV_BADGE_R, row.right() - G3);
        assert!(c.x - NAV_BADGE_R > row.left() + G3 + 20.0 + G3 + 80.0);
        assert_eq!((NAV_BADGE_R / G1).fract(), 0.0);
    }

    #[test]
    fn theme_preference_resolves_and_preserves_old_choices() {
        // Old state files: explicit dark/light survive exactly, and an
        // unknown label keeps the long-standing Dark default.
        assert_eq!(ThemePreference::from_label("dark"), ThemePreference::Dark);
        assert_eq!(ThemePreference::from_label("light"), ThemePreference::Light);
        assert_eq!(ThemePreference::from_label(""), ThemePreference::Dark);
        assert_eq!(ThemePreference::from_label("junk"), ThemePreference::Dark);
        // Pinned choices ignore the Windows app mode entirely.
        assert_eq!(ThemePreference::Dark.resolve(Some(true)), ThemeKind::Dark);
        assert_eq!(
            ThemePreference::Light.resolve(Some(false)),
            ThemeKind::Light
        );
        // System follows a read value; unread falls back to Dark.
        assert_eq!(
            ThemePreference::System.resolve(Some(true)),
            ThemeKind::Light
        );
        assert_eq!(
            ThemePreference::System.resolve(Some(false)),
            ThemeKind::Dark
        );
        assert_eq!(ThemePreference::System.resolve(None), ThemeKind::Dark);
        // Labels round-trip, so the saved choice is the shown choice.
        for pref in ThemePreference::ALL {
            assert_eq!(ThemePreference::from_label(pref.label()), pref);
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
    fn atom_grid_columns_rows_and_controls_line_up() {
        // 1440 window: sidebar, page padding and scrollbar gutter
        // leave 1168 of content; two equal columns plus one gutter
        // fill it exactly, outer edges flush.
        let content = 1440.0 - SIDEBAR_W - PAGE_PAD * 2.0 - SCROLL_GUTTER;
        assert_eq!(content, 1168.0);
        let col = settings_col_width(content);
        assert_eq!(col, 576.0);
        assert_eq!(col * 2.0 + GUTTER, content);
        // Card inner width, then label + gutter + track + gutter +
        // value fills it exactly; every track shares both edges.
        let inner = col - CARD_PAD * 2.0;
        assert_eq!(inner, 536.0);
        let track = slider_track_width(inner);
        assert_eq!(LABEL_W + GUTTER + track + GUTTER + VALUE_W, inner);
        assert!(track >= 240.0, "track {track} too short to aim at");
        // Segmented buttons are equal and end flush right.
        let btn = segmented_btn_width(inner, 3);
        assert_eq!(LABEL_W + GUTTER + btn * 3.0 + G2 * 2.0, inner);
        assert!(btn >= 96.0, "segmented button {btn} too narrow");
        // Narrowest two-column content still leaves a usable track,
        // and stacked (940 window) cards keep the same row geometry
        // with a longer track, never a clipped one.
        let min_col = settings_col_width(TWO_COL_MIN_W);
        assert!(slider_track_width(min_col - CARD_PAD * 2.0) >= 160.0);
        let stacked = 940.0 - SIDEBAR_W - PAGE_PAD * 2.0 - SCROLL_GUTTER;
        assert!(stacked < TWO_COL_MIN_W);
        assert!(slider_track_width(stacked - CARD_PAD * 2.0) > track);
        // Row and control heights stay on the 4 px grid.
        for h in [ROW_H, SWITCH_ROW_H, CONTROL_H, CARD_HEADER_H] {
            assert_eq!(h % G1, 0.0);
        }
        const { assert!(CONTROL_H < ROW_H) }
    }

    #[test]
    fn two_col_rows_fill_the_width_exactly() {
        // Scan / About two-column rows: two columns + the single
        // explicit G3 gap = content width, no 8 px overflow, at
        // the two-column threshold and wide widths alike.
        for w in [980.0, 1168.0, 1648.0] {
            assert_eq!(two_col_width(w) * 2.0 + G3, w);
        }
        assert_eq!(two_col_width(0.0), 0.0);
    }

    #[test]
    fn reduced_motion_spinner_requests_no_repaint() {
        // The whole point: a static ring must not arm the vsync
        // repaint egui's Spinner requests every frame.
        let ctx = egui::Context::default();
        // Warm frame first: egui itself requests one repaint on
        // the very first frame whatever is painted.
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                spinner(ui, &palette(ThemeKind::Dark), 18.0, true);
            });
        });
        let out = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                spinner(ui, &palette(ThemeKind::Dark), 18.0, true);
            });
        });
        assert_eq!(
            out.viewport_output[&egui::ViewportId::ROOT].repaint_delay,
            std::time::Duration::MAX
        );
        // And the animated one really does ask for the next frame,
        // so the reduced branch is the difference, not the harness.
        let ctx = egui::Context::default();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                spinner(ui, &palette(ThemeKind::Dark), 18.0, false);
            });
        });
        let out = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                spinner(ui, &palette(ThemeKind::Dark), 18.0, false);
            });
        });
        assert_eq!(
            out.viewport_output[&egui::ViewportId::ROOT].repaint_delay,
            std::time::Duration::ZERO
        );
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
