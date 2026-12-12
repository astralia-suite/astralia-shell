//! Item chips: icon cells, pills and labels.

use super::style::StyleSpec;
use crate::base::animation::AnimationManager;
use crate::config::bar_config::layout as bar_layout;
use crate::render::canvas::{Canvas, FontFamily, GroupOptions, TextStyle};
use crate::render::geometry::Rect;
use crate::render::marquee::{MarqueeTextState, draw_marquee_text, marquee_scroll_update};
use crate::render::sticker::{StickerStyle, sticker};
use crate::render::theme::palette;
use crate::render::tokens::{Color, with_alpha};

const ICON_STYLE: TextStyle =
    TextStyle { family: FontFamily::Icon, px: bar_layout::ICON_PX as i32, bold: false, max_width: 0, wrap: false };
const TEXT_STYLE: TextStyle =
    TextStyle { family: FontFamily::Text, px: bar_layout::TEXT_PX, bold: false, max_width: 0, wrap: false };
const NAME_STYLE: TextStyle = TextStyle {
    family: FontFamily::Text,
    px: bar_layout::WORKSPACE_INFO_NAME_PX,
    bold: false,
    max_width: 0,
    wrap: false,
};
const TITLE_STYLE: TextStyle = TextStyle {
    family: FontFamily::Text,
    px: bar_layout::WORKSPACE_INFO_TITLE_PX,
    bold: false,
    max_width: 0,
    wrap: false,
};

/// Sets a lead number apart from the label after it.
pub const DOT: &str = "·";

const CLIPPED: GroupOptions = GroupOptions { scale: 1.0, clip: true, radius: 0.0, rotation: 0.0 };

/// One icon and its label inside a shared pill.
pub struct IconCell<'a> {
    pub glyph: &'a str,
    pub icon_w: f32,
    pub label: &'a str,
    pub label_w: f32,
    pub amount: f32,
    pub marquee: &'a mut MarqueeTextState,
}

/// Width of an icon followed by `amount` of its label (0 collapsed, 1 expanded).
pub fn icon_cell_extent(icon_w: f32, label_w: f32, amount: f32) -> f32 {
    if label_w > 0.0 { icon_w + (label_w + bar_layout::LABEL_GAP) * amount } else { icon_w }
}

/// The box a label `label_w` wide gets: its own width up to `LABEL_CAP`; past that it scrolls.
pub fn label_box(label_w: f32) -> f32 {
    label_w.min(bar_layout::LABEL_CAP)
}

/// The box a two-line title `text_w` wide gets in an item whose collapsed width is `collapsed`.
pub fn info_box(text_w: f32, collapsed: f32) -> f32 {
    text_w.min(bar_layout::WORKSPACE_INFO_CAP - collapsed - bar_layout::LABEL_GAP)
}

/// `text` in a box `w` wide, scrolling when it is wider; hidden text (`alpha` 0) stops scrolling.
#[allow(clippy::too_many_arguments)]
fn label(
    canvas: &mut dyn Canvas,
    am: &mut AnimationManager,
    s: &mut MarqueeTextState,
    text: &str,
    style: TextStyle,
    x: f32,
    y: f32,
    w: f32,
    color: Color,
    alpha: f32,
) {
    if text.is_empty() || alpha <= 0.0 {
        marquee_scroll_update(am, s, "", 0.0, 0.0);
        return;
    }
    draw_marquee_text(canvas, am, s, text, style, x, y, w, with_alpha(color, alpha));
}

pub fn chip_fill() -> Color {
    palette().accent_container
}

pub fn paint_ringed(canvas: &mut dyn Canvas, style: &StyleSpec, r: Rect, fill: Color) {
    let s = StickerStyle {
        outline: style.border,
        border_width: style.border_width,
        shadow: style.shadow,
        shadow_color: Some(style.shadow_color),
        shadow_dx: Some(style.shadow_dx),
        ring: None,
    };
    sticker(canvas, r, style.radius, fill, &s);
}

/// A pill background, for the styles that draw one per item.
pub fn paint_pill(canvas: &mut dyn Canvas, style: &StyleSpec, r: Rect, fill: Color) {
    if style.has_pill_bg() {
        paint_ringed(canvas, style, r, fill);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn paint_icon_label(
    canvas: &mut dyn Canvas,
    style: &StyleSpec,
    r: Rect,
    glyph: &str,
    text: &str,
    label_alpha: f32,
    am: &mut AnimationManager,
    marquee: &mut MarqueeTextState,
) {
    let p = palette();
    let pad = r.h * style.pad_ratio;
    let dy = style.text_lift;
    canvas.begin_group(r, CLIPPED);
    let icon = canvas.measure(glyph, &ICON_STYLE);
    canvas.text(glyph, &ICON_STYLE, pad, (r.h - icon.h) / 2.0 - dy, p.text);
    let size = canvas.measure(text, &TEXT_STYLE);
    let x = pad + icon.w + bar_layout::LABEL_GAP;
    let y = (r.h - size.h) / 2.0 - dy;
    label(canvas, am, marquee, text, TEXT_STYLE, x, y, label_box(size.w), p.text, label_alpha);
    canvas.end_group();
}

/// The workspace info: an optional lead number and dot, then name over title.
#[allow(clippy::too_many_arguments)]
pub fn paint_two_lines(
    canvas: &mut dyn Canvas,
    style: &StyleSpec,
    r: Rect,
    glyph: &str,
    lead: &str,
    title: &str,
    detail: &str,
    amount: f32,
    am: &mut AnimationManager,
    marquee: &mut [MarqueeTextState; 2],
) {
    let p = palette();
    let pad = r.h * style.pad_ratio;
    let dy = style.text_lift;
    canvas.begin_group(r, CLIPPED);
    let icon = canvas.measure(glyph, &ICON_STYLE);
    canvas.text(glyph, &ICON_STYLE, pad, (r.h - icon.h) / 2.0 - dy, p.text);
    let first_style = if detail.is_empty() { TEXT_STYLE } else { NAME_STYLE };
    let a = canvas.measure(title, &first_style);
    let b = canvas.measure(detail, &TITLE_STYLE);
    let mut x = pad + icon.w + bar_layout::LABEL_GAP;
    if !lead.is_empty() {
        for part in [lead, DOT] {
            let size = canvas.measure(part, &TEXT_STYLE);
            canvas.text(part, &TEXT_STYLE, x, (r.h - size.h) / 2.0 - dy, with_alpha(p.text, amount));
            x += size.w + bar_layout::LABEL_GAP;
        }
    }
    // Centred like single-line labels; the title tucks into the name's descent to keep clear of the ring.
    let tuck = if detail.is_empty() { 0.0 } else { bar_layout::WORKSPACE_INFO_LINE_TUCK };
    let stacked = if detail.is_empty() { a.h } else { a.h + b.h - tuck };
    let y = (r.h - stacked) / 2.0 - dy;
    let w = if detail.is_empty() { label_box(a.w) } else { info_box(a.w.max(b.w), icon.w + 2.0 * pad) };
    let [name, line] = marquee;
    label(canvas, am, name, title, first_style, x, y, w, p.text, amount);
    label(canvas, am, line, detail, TITLE_STYLE, x, y + a.h - tuck, w, p.text_muted, amount);
    canvas.end_group();
}

pub fn paint_badge(canvas: &mut dyn Canvas, style: &StyleSpec, r: Rect, text: &str, fill: Color) {
    paint_pill(canvas, style, r, fill);
    let size = canvas.measure(text, &TEXT_STYLE);
    canvas.text(
        text,
        &TEXT_STYLE,
        r.x + (r.w - size.w) / 2.0,
        r.y + (r.h - size.h) / 2.0 - style.text_lift,
        palette().text,
    );
}

pub fn paint_icon_row(
    canvas: &mut dyn Canvas,
    style: &StyleSpec,
    r: Rect,
    cells: &mut [IconCell],
    gap: f32,
    am: &mut AnimationManager,
) {
    let p = palette();
    paint_pill(canvas, style, r, chip_fill());
    let mut x = r.h * style.pad_ratio;
    let dy = style.text_lift;
    canvas.begin_group(r, CLIPPED);
    for cell in cells {
        let icon = canvas.measure(cell.glyph, &ICON_STYLE);
        canvas.text(cell.glyph, &ICON_STYLE, x, (r.h - icon.h) / 2.0 - dy, p.text);
        let w = label_box(cell.label_w);
        let alpha = if cell.label_w > 0.0 { cell.amount } else { 0.0 };
        let y = (r.h - canvas.measure(cell.label, &TEXT_STYLE).h) / 2.0 - dy;
        let lx = x + cell.icon_w + bar_layout::LABEL_GAP;
        label(canvas, am, cell.marquee, cell.label, TEXT_STYLE, lx, y, w, p.text, alpha);
        x += icon_cell_extent(cell.icon_w, w, cell.amount) + gap;
    }
    canvas.end_group();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::settings::BarStyle;
    use crate::modules::bar::paint::style::style_spec;
    use crate::render::recording_canvas::RecordingCanvas;

    #[test]
    fn long_label_caps_and_scrolls() {
        let style = style_spec(BarStyle::Continuous, true);
        let r = Rect { x: 0.0, y: 0.0, w: 300.0, h: 30.0 };
        let (mut canvas, mut am, mut s) = (RecordingCanvas::default(), AnimationManager::default(), Default::default());
        let long = "x".repeat(100);
        assert_eq!(label_box(canvas.measure(&long, &TEXT_STYLE).w), bar_layout::LABEL_CAP);
        paint_icon_label(&mut canvas, &style, r, "g", &long, 1.0, &mut am, &mut s);
        assert!(s.marqueeing && am.has_active(), "past the cap, it scrolls");
        paint_icon_label(&mut canvas, &style, r, "g", &long, 0.0, &mut am, &mut s);
        assert!(!s.marqueeing && !am.has_active(), "hidden, it stops");
        paint_icon_label(&mut canvas, &style, r, "g", "short", 1.0, &mut am, &mut s);
        assert!(!s.marqueeing, "a short label sits still");
    }
}
