//! Edit mode for one output's widgets: where things may go (inside the output, never overlapping),
//! snapping, the shelf of widgets to add, the badges on the selected widget, and their drawing.

use crate::config::settings::WidgetKind;
use crate::render::canvas::{Canvas, FontFamily, GroupOptions, TextStyle};
use crate::render::geometry::Rect;
use crate::render::icons;
use crate::render::sticker::{StickerStyle, selectable, sticker};
use crate::render::theme::palette;
use crate::render::tokens::{Color, metrics, with_alpha};

/// The snap grid's cell, in logical px.
pub const GRID: f32 = 16.0;
/// How close an edge or centre must come to a guide to snap to it.
const SNAP: f32 = 8.0;
/// Badges and shelf cards are sized for a fingertip.
const BADGE: f32 = 40.0;
const CARD: f32 = 88.0;
const GAP: f32 = 12.0;
const PAD: f32 = 16.0;
const LABEL: TextStyle = TextStyle {
    family: FontFamily::Text,
    px: 13,
    bold: true,
    max_width: 0,
    wrap: false,
};
const ICON: TextStyle = TextStyle {
    family: FontFamily::Icon,
    px: 22,
    bold: false,
    max_width: 0,
    wrap: false,
};

/// Whether two boxes share area; touching edges do not count.
fn overlaps(a: Rect, b: Rect) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}

/// True when `c` lies inside `output` and overlaps no box but `skip`; empty boxes are ignored.
pub fn fits(boxes: &[Rect], skip: Option<usize>, c: Rect, output: Rect) -> bool {
    let inside = c.x >= output.x
        && c.y >= output.y
        && c.x + c.w <= output.x + output.w
        && c.y + c.h <= output.y + output.h;
    inside
        && boxes
            .iter()
            .enumerate()
            .all(|(i, b)| Some(i) == skip || b.w <= 0.0 || !overlaps(c, *b))
}

/// `(x, y)` moved just enough that a `size` box there lies inside `area`; a box bigger than the
/// area is pinned to its top-left.
pub fn clamp_into(x: f32, y: f32, size: (f32, f32), area: Rect) -> (f32, f32) {
    let axis = |v: f32, len: f32, start: f32, span: f32| v.min(start + span - len).max(start);
    (
        axis(x, size.0, area.x, area.w),
        axis(y, size.1, area.y, area.h),
    )
}

/// Snaps a moving box's top-left `(x, y)`: each axis takes the nearest guide within `SNAP` among the
/// output's centre line, the other boxes' edges and, when `grid`, the grid; else it stays.
pub fn snap(
    x: f32,
    y: f32,
    size: (f32, f32),
    boxes: &[Rect],
    skip: Option<usize>,
    output: Rect,
    grid: bool,
) -> (f32, f32) {
    let axis = |at: f32, len: f32, centre: f32, edges: Vec<f32>, grid_origin: f32| {
        // Candidate offsets that line up the box's start, centre or end with a guide.
        let mut best: Option<f32> = None;
        let mut consider = |shift: f32| {
            if shift.abs() <= SNAP && best.is_none_or(|b| shift.abs() < b.abs()) {
                best = Some(shift);
            }
        };
        consider(centre - (at + len / 2.0));
        for e in edges {
            consider(e - at);
            consider(e - (at + len));
        }
        if grid {
            consider(((at - grid_origin) / GRID).round() * GRID + grid_origin - at);
        }
        at + best.unwrap_or(0.0)
    };
    let others = || {
        boxes
            .iter()
            .enumerate()
            .filter(move |&(i, b)| Some(i) != skip && b.w > 0.0)
            .map(|(_, b)| *b)
    };
    let xs = others()
        .flat_map(|b| [b.x, b.x + b.w])
        .chain([output.x, output.x + output.w])
        .collect();
    let ys = others()
        .flat_map(|b| [b.y, b.y + b.h])
        .chain([output.y, output.y + output.h])
        .collect();
    (
        axis(x, size.0, output.x + output.w / 2.0, xs, output.x),
        axis(y, size.1, output.y + output.h / 2.0, ys, output.y),
    )
}

/// The first free grid position for a `w` × `h` box inside `area`, row by row.
// A scan over every grid cell, O(cells × widgets); fine for a handful of widgets per output.
pub fn free_spot(boxes: &[Rect], w: f32, h: f32, area: Rect) -> Option<(f32, f32)> {
    let steps = |len: f32, size: f32| 0..=((len - size) / GRID).floor().max(-1.0) as i32;
    steps(area.h, h)
        .flat_map(|row| {
            steps(area.w, w)
                .map(move |col| (area.x + col as f32 * GRID, area.y + row as f32 * GRID))
        })
        .find(|&(x, y)| fits(boxes, None, Rect { x, y, w, h }, area))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShelfItem {
    Add(WidgetKind),
    Done,
}

/// The shelf and its cards: a column on the right of a portrait output, a row along the bottom of a
/// landscape one.
pub fn shelf(output: Rect) -> (Rect, Vec<(Rect, ShelfItem)>) {
    let items: Vec<ShelfItem> = WidgetKind::ALL
        .into_iter()
        .map(ShelfItem::Add)
        .chain([ShelfItem::Done])
        .collect();
    let thickness = CARD + 2.0 * PAD;
    let run = items.len() as f32 * (CARD + GAP) - GAP;
    let portrait = output.h > output.w;
    let strip = if portrait {
        Rect {
            x: output.x + output.w - thickness,
            y: output.y,
            w: thickness,
            h: output.h,
        }
    } else {
        Rect {
            x: output.x,
            y: output.y + output.h - thickness,
            w: output.w,
            h: thickness,
        }
    };
    let cards = items
        .into_iter()
        .enumerate()
        .map(|(i, item)| {
            let along = i as f32 * (CARD + GAP);
            let r = if portrait {
                Rect {
                    x: strip.x + PAD,
                    y: strip.y + (strip.h - run) / 2.0 + along,
                    w: CARD,
                    h: CARD,
                }
            } else {
                Rect {
                    x: strip.x + (strip.w - run) / 2.0 + along,
                    y: strip.y + PAD,
                    w: CARD,
                    h: CARD,
                }
            };
            (r, item)
        })
        .collect();
    (strip, cards)
}

/// Where new widgets may be placed: the output without the shelf.
pub fn placement_area(output: Rect) -> Rect {
    let (strip, _) = shelf(output);
    if output.h > output.w {
        Rect {
            w: output.w - strip.w,
            ..output
        }
    } else {
        Rect {
            h: output.h - strip.h,
            ..output
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Badge {
    Remove,
    Turn,
    Resize,
}

/// The selected widget's badges, centred on its corners: remove top-right, turn top-left, resize
/// bottom-right; each kept inside `output` so a widget at an edge can still be grabbed.
pub fn badges(b: Rect, output: Rect) -> [(Rect, Badge); 3] {
    let at = |x: f32, y: f32| {
        let (x, y) = clamp_into(x - BADGE / 2.0, y - BADGE / 2.0, (BADGE, BADGE), output);
        Rect {
            x,
            y,
            w: BADGE,
            h: BADGE,
        }
    };
    [
        (at(b.x + b.w, b.y), Badge::Remove),
        (at(b.x, b.y), Badge::Turn),
        (at(b.x + b.w, b.y + b.h), Badge::Resize),
    ]
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Drag {
    /// Moving the selected widget; the pointer's offset from its box's top-left, and where the box
    /// was when the drag began, to go back to when it is dropped on another widget.
    Move { dx: f32, dy: f32, from: (f32, f32) },
    /// Resizing it from its top-left; its scale and box when the drag began.
    Resize { scale: f32, from: Rect },
}

/// What one output's edit mode holds between events.
#[derive(Debug, Default)]
pub struct Edit {
    pub selected: Option<usize>,
    pub drag: Option<Drag>,
    /// Whether the grid shows and snaps; `G` flips it.
    pub grid: bool,
    /// The pointer, for hover highlights on the shelf and badges.
    pub pointer: Option<(f64, f64)>,
    /// The dragged widget overlaps another one: drawn red, and dropped back where it started.
    pub blocked: bool,
}

impl Edit {
    pub fn new() -> Edit {
        Edit {
            grid: true,
            ..Edit::default()
        }
    }
}

fn centered(canvas: &mut dyn Canvas, text: &str, style: &TextStyle, r: Rect, color: Color) {
    let size = canvas.measure(text, style);
    canvas.text(
        text,
        style,
        r.x + (r.w - size.w) / 2.0,
        r.y + (r.h - size.h) / 2.0,
        color,
    );
}

fn hovered(edit: &Edit, r: Rect) -> bool {
    edit.pointer.is_some_and(|(x, y)| r.contains(x, y))
}

/// Under the widgets: a veil over whatever is behind, the grid while dragging, and the centre guides.
pub fn paint_under(canvas: &mut dyn Canvas, edit: &Edit, output: Rect) {
    let p = palette();
    canvas.rect(output, with_alpha(p.ink, 0.35));
    if edit.grid && edit.drag.is_some() {
        let line = with_alpha(p.paper, 0.10);
        let step = GRID * 4.0;
        let mut x = output.x;
        while x < output.x + output.w {
            canvas.rect(
                Rect {
                    x,
                    y: output.y,
                    w: 1.0,
                    h: output.h,
                },
                line,
            );
            x += step;
        }
        let mut y = output.y;
        while y < output.y + output.h {
            canvas.rect(
                Rect {
                    x: output.x,
                    y,
                    w: output.w,
                    h: 1.0,
                },
                line,
            );
            y += step;
        }
    }
    let guide = with_alpha(p.accent, 0.45);
    canvas.rect(
        Rect {
            x: output.x + output.w / 2.0 - 1.0,
            y: output.y,
            w: 2.0,
            h: output.h,
        },
        guide,
    );
    canvas.rect(
        Rect {
            x: output.x,
            y: output.y + output.h / 2.0 - 1.0,
            w: output.w,
            h: 2.0,
        },
        guide,
    );
}

/// A strip of washi tape across the corner at `(x, y)`, tilted by `angle` degrees.
fn tape(canvas: &mut dyn Canvas, x: f32, y: f32, angle: f32, color: Color, stripe: Color) {
    let r = Rect {
        x: x - 30.0,
        y: y - 10.0,
        w: 60.0,
        h: 20.0,
    };
    canvas.begin_group(
        r,
        GroupOptions {
            rotation: angle,
            ..GroupOptions::default()
        },
    );
    canvas.rect(
        Rect {
            x: 0.0,
            y: 0.0,
            w: r.w,
            h: r.h,
        },
        color,
    );
    for i in 0..4 {
        canvas.rect(
            Rect {
                x: 6.0 + i as f32 * 14.0,
                y: 0.0,
                w: 5.0,
                h: r.h,
            },
            stripe,
        );
    }
    canvas.end_group();
}

fn badge(canvas: &mut dyn Canvas, r: Rect, kind: Badge, hot: bool) {
    let p = palette();
    let style = StickerStyle {
        outline: p.border_outer,
        border_width: metrics::BORDER_THIN,
        shadow: metrics::SHADOW_WIDGET,
        ..StickerStyle::default()
    };
    let fill = match (kind, hot) {
        (_, true) => p.pop_a,
        (Badge::Remove, false) => p.pop_c,
        _ => p.accent_container,
    };
    sticker(canvas, r, r.w / 2.0, fill, &style);
    let face = Rect {
        h: r.h - metrics::SHADOW_WIDGET,
        ..r
    };
    match kind {
        Badge::Remove => centered(canvas, icons::CLOSE, &ICON, face, p.text),
        Badge::Turn => centered(canvas, icons::REFRESH, &ICON, face, p.text),
        // A chevron turned to point out of the corner.
        Badge::Resize => {
            canvas.begin_group(
                face,
                GroupOptions {
                    rotation: 45.0,
                    ..GroupOptions::default()
                },
            );
            centered(
                canvas,
                icons::CHEVRON_RIGHT,
                &ICON,
                Rect {
                    x: 0.0,
                    y: 0.0,
                    ..face
                },
                p.text,
            );
            canvas.end_group();
        }
    }
}

fn kind_icon(kind: WidgetKind) -> &'static str {
    match kind {
        WidgetKind::Clock => icons::CLOCK,
        WidgetKind::Calendar => icons::CALENDAR,
        WidgetKind::Media => icons::MUSIC_NOTE,
        WidgetKind::Sysmon => icons::CPU,
        WidgetKind::Sticker => icons::WALLPAPER,
    }
}

/// Over the widgets: the selection's outline, tape and badges, then the shelf.
pub fn paint_over(canvas: &mut dyn Canvas, edit: &Edit, boxes: &[Rect], output: Rect) {
    let p = palette();
    // The shelf steps aside while something is dragged, so the space under it can be used.
    let (strip, cards) = if edit.drag.is_some() {
        (Rect::default(), Vec::new())
    } else {
        shelf(output)
    };
    let style = StickerStyle {
        outline: p.border_outer,
        border_width: metrics::BORDER_THICK,
        shadow: metrics::SHADOW_OFFSET,
        ..StickerStyle::default()
    };
    if strip.w > 0.0 {
        let inset = Rect {
            x: strip.x + 6.0,
            y: strip.y + 6.0,
            w: strip.w - 12.0,
            h: strip.h - 12.0,
        };
        sticker(canvas, inset, metrics::RADIUS_CARD, p.paper, &style);
    }
    for (r, item) in cards {
        let hot = hovered(edit, r);
        let (icon, label) = match item {
            ShelfItem::Add(kind) => (kind_icon(kind), kind.name()),
            ShelfItem::Done => (icons::CHECK, "done"),
        };
        selectable(
            canvas,
            r,
            metrics::RADIUS_CARD,
            item == ShelfItem::Done,
            hot,
            p.surface,
            1.0,
        );
        centered(canvas, icon, &ICON, Rect { h: r.h * 0.62, ..r }, p.text);
        centered(
            canvas,
            label,
            &LABEL,
            Rect {
                y: r.y + r.h * 0.55,
                h: r.h * 0.35,
                ..r
            },
            p.text,
        );
        if item != ShelfItem::Done {
            let plus = Rect {
                x: r.x + r.w - 20.0,
                y: r.y - 8.0,
                w: 26.0,
                h: 26.0,
            };
            let style = StickerStyle {
                outline: p.border_outer,
                border_width: metrics::BORDER_THIN,
                shadow: 0.0,
                ..StickerStyle::default()
            };
            sticker(canvas, plus, 13.0, p.pop_b, &style);
            centered(canvas, "+", &LABEL, plus, p.text);
        }
    }
    // Over the shelf, so a widget's badges stay reachable next to it.
    if let Some(b) = edit
        .selected
        .and_then(|i| boxes.get(i))
        .filter(|b| b.w > 0.0)
    {
        let ring = Rect {
            x: b.x - 4.0,
            y: b.y - 4.0,
            w: b.w + 8.0,
            h: b.h + 8.0,
        };
        let color = if edit.blocked { p.critical } else { p.accent };
        canvas.rounded(
            ring,
            metrics::RADIUS_CARD,
            Color::default(),
            metrics::BORDER_THICK,
            color,
        );
        tape(
            canvas,
            b.x + 18.0,
            b.y + b.h - 10.0,
            35.0,
            with_alpha(p.pop_b, 0.85),
            with_alpha(p.paper, 0.45),
        );
        tape(
            canvas,
            b.x + b.w / 2.0,
            b.y - 2.0,
            -6.0,
            with_alpha(p.pop_a, 0.85),
            with_alpha(p.paper, 0.45),
        );
        if edit.drag.is_none() {
            for (r, kind) in badges(*b, output) {
                badge(canvas, r, kind, hovered(edit, r));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OUT: Rect = Rect {
        x: 0.0,
        y: 0.0,
        w: 400.0,
        h: 300.0,
    };

    fn r(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }

    #[test]
    fn no_overlap() {
        let boxes = [
            r(0.0, 0.0, 100.0, 100.0),
            r(200.0, 0.0, 100.0, 100.0),
            Rect::default(),
        ];
        assert!(
            fits(&boxes, None, r(100.0, 0.0, 100.0, 50.0), OUT),
            "touching edges is allowed"
        );
        assert!(
            !fits(&boxes, None, r(99.0, 0.0, 20.0, 20.0), OUT),
            "sharing area is not"
        );
        assert!(
            fits(&boxes, Some(0), r(10.0, 10.0, 20.0, 20.0), OUT),
            "a widget does not block itself"
        );
        assert!(
            !fits(&boxes, None, r(350.0, 250.0, 60.0, 60.0), OUT),
            "it must stay inside the output"
        );
        assert!(
            fits(&boxes, None, r(0.0, 150.0, 400.0, 150.0), OUT),
            "a closed widget's empty box blocks nothing"
        );

        assert_eq!(
            clamp_into(390.0, -5.0, (50.0, 50.0), OUT),
            (350.0, 0.0),
            "pulled back inside"
        );
        assert_eq!(
            clamp_into(10.0, 20.0, (50.0, 50.0), OUT),
            (10.0, 20.0),
            "inside already: unchanged"
        );
        assert_eq!(
            clamp_into(30.0, 30.0, (500.0, 50.0), OUT),
            (0.0, 30.0),
            "wider than the area: pinned to its left"
        );
    }

    #[test]
    fn snapping() {
        let boxes = [r(0.0, 0.0, 100.0, 100.0)];
        assert_eq!(
            snap(105.0, 257.0, (40.0, 40.0), &boxes, None, OUT, false),
            (100.0, 260.0),
            "to a neighbour's edge, and to the output's bottom edge"
        );
        assert_eq!(
            snap(177.0, 135.0, (40.0, 30.0), &[], None, OUT, false),
            (180.0, 135.0),
            "to the centre line"
        );
        assert_eq!(
            snap(37.0, 251.0, (10.0, 10.0), &[], None, OUT, true),
            (32.0, 256.0),
            "to the grid"
        );
        assert_eq!(
            snap(37.0, 251.0, (10.0, 10.0), &[], None, OUT, false),
            (37.0, 251.0),
            "no grid, nothing near: stays"
        );
        assert_eq!(
            snap(105.0, 10.0, (40.0, 40.0), &boxes, Some(0), OUT, false),
            (105.0, 10.0),
            "its own edges are no guide"
        );
    }

    #[test]
    fn free_spots() {
        let boxes = [r(0.0, 0.0, 100.0, 100.0)];
        assert_eq!(
            free_spot(&boxes, 50.0, 50.0, OUT),
            Some((112.0, 0.0)),
            "the first free grid cell on the top row"
        );
        assert_eq!(
            free_spot(&[r(0.0, 0.0, 400.0, 300.0)], 10.0, 10.0, OUT),
            None,
            "a full output has none"
        );
        assert_eq!(
            free_spot(&[], 500.0, 10.0, OUT),
            None,
            "nor for a box wider than it"
        );
    }

    #[test]
    fn shelf_layout() {
        let (strip, cards) = shelf(r(0.0, 0.0, 682.0, 2560.0));
        assert!(
            strip.x > 500.0 && strip.h == 2560.0,
            "a column on the right of a portrait output"
        );
        assert_eq!(cards.len(), WidgetKind::ALL.len() + 1);
        assert!(
            cards
                .iter()
                .all(|(c, _)| c.x >= strip.x && c.x + c.w <= strip.x + strip.w),
            "cards sit inside it"
        );
        assert_eq!(
            placement_area(r(0.0, 0.0, 682.0, 2560.0)).w,
            strip.x,
            "new widgets stay clear of it"
        );
        let (row, _) = shelf(r(0.0, 0.0, 1920.0, 1080.0));
        assert!(
            row.y > 900.0 && row.w == 1920.0,
            "a row along the bottom of a landscape one"
        );
        let at_edge = badges(r(300.0, 250.0, 100.0, 50.0), OUT);
        assert_eq!(at_edge[0].1, Badge::Remove);
        assert!(
            at_edge
                .iter()
                .all(|(b, _)| b.x + b.w <= OUT.w && b.y + b.h <= OUT.h),
            "badges at the corner stay on screen"
        );
    }
}
