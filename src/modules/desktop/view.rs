//! How each desktop widget looks: the shell's sticker style with see-through faces. Every painter
//! draws from the origin, records its tappable regions and returns its size.

use crate::config::desktop_config as cfg;
use crate::render::canvas::{Canvas, FontFamily, GroupOptions, NO_IMAGE, TextStyle};
use crate::render::geometry::Rect;
use crate::render::icons;
use crate::render::sticker::{StickerStyle, sticker};
use crate::render::theme::palette;
use crate::render::tokens::{Color, with_alpha};

/// What a tap on a region does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Previous,
    PlayPause,
    Next,
}

pub type Regions = Vec<(Rect, Action)>;

fn style(px: i32, bold: bool) -> TextStyle {
    TextStyle {
        family: FontFamily::Text,
        px,
        bold,
        max_width: 0,
        wrap: false,
    }
}

fn icon_style(px: i32) -> TextStyle {
    TextStyle {
        family: FontFamily::Icon,
        px,
        bold: false,
        max_width: 0,
        wrap: false,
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

fn circle(
    canvas: &mut dyn Canvas,
    cx: f32,
    cy: f32,
    radius: f32,
    fill: Color,
    border: f32,
    border_color: Color,
) {
    let r = Rect {
        x: cx - radius,
        y: cy - radius,
        w: 2.0 * radius,
        h: 2.0 * radius,
    };
    canvas.rounded(r, radius, fill, border, border_color);
}

/// A translucent card: an ink shadow, a see-through paper face, an ink outline and a paper rim.
pub fn card(canvas: &mut dyn Canvas, r: Rect, radius: f32) {
    let p = palette();
    let none = Color::default();
    canvas.rounded(
        Rect {
            x: r.x + cfg::SHADOW_DX,
            y: r.y + cfg::SHADOW_DY,
            ..r
        },
        radius,
        with_alpha(p.ink, cfg::SHADOW_ALPHA),
        0.0,
        none,
    );
    canvas.rounded(
        r,
        radius,
        with_alpha(p.paper, cfg::FACE_ALPHA),
        cfg::OUTLINE,
        p.ink,
    );
    let rim = Rect {
        x: r.x + cfg::OUTLINE,
        y: r.y + cfg::OUTLINE,
        w: r.w - 2.0 * cfg::OUTLINE,
        h: r.h - 2.0 * cfg::OUTLINE,
    };
    canvas.rounded(
        rim,
        (radius - cfg::OUTLINE).max(0.0),
        none,
        cfg::RIM,
        with_alpha(p.paper, cfg::RIM_ALPHA),
    );
}

/// A solid pill tag with bold ink text, the shell's sticker in `fill`.
fn tag(canvas: &mut dyn Canvas, r: Rect, fill: Color, text: &str, px: i32) {
    let p = palette();
    let look = StickerStyle {
        outline: p.ink,
        border_width: cfg::OUTLINE,
        shadow: cfg::TAG_SHADOW,
        shadow_color: Some(p.ink),
        ..StickerStyle::default()
    };
    sticker(
        canvas,
        Rect {
            h: r.h + cfg::TAG_SHADOW,
            ..r
        },
        r.h / 2.0,
        fill,
        &look,
    );
    centered(canvas, text, &style(px, true), r, p.ink);
}

/// A strip of washi tape centred on `(cx, cy)`, turned `angle` degrees clockwise.
fn tape(canvas: &mut dyn Canvas, cx: f32, cy: f32, angle: f32, color: Color) {
    let p = palette();
    let r = Rect {
        x: cx - cfg::TAPE_W / 2.0,
        y: cy - cfg::TAPE_H / 2.0,
        w: cfg::TAPE_W,
        h: cfg::TAPE_H,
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
        with_alpha(color, cfg::TAPE_ALPHA),
    );
    let mut x = 6.0;
    while x + 5.0 <= r.w {
        canvas.rect(
            Rect {
                x,
                y: 0.0,
                w: 5.0,
                h: r.h,
            },
            with_alpha(p.paper, 0.35),
        );
        x += cfg::TAPE_STRIPE;
    }
    canvas.end_group();
}

/// Text with an ink edge all round, readable straight on the wallpaper.
fn outlined(canvas: &mut dyn Canvas, text: &str, style: &TextStyle, x: f32, y: f32, edge: f32) {
    let p = palette();
    for k in 0..16 {
        let a = k as f32 * std::f32::consts::PI / 8.0;
        canvas.text(text, style, x + edge * a.cos(), y + edge * a.sin(), p.ink);
    }
    canvas.text(text, style, x, y, p.paper);
}

/// `HH:MM` outlined on the wallpaper, a seconds tag beside it and a date tag under it.
pub fn clock(canvas: &mut dyn Canvas, tm: &libc::tm) -> (f32, f32) {
    let p = palette();
    let at = |pattern: &str| crate::base::wall_clock::format_tm(tm, pattern);
    let big = style(cfg::CLOCK_PX, true);
    let time = at("%H:%M");
    let w = canvas.measure(&time, &big).w;
    outlined(
        canvas,
        &time,
        &big,
        cfg::CLOCK_EDGE,
        cfg::CLOCK_EDGE,
        cfg::CLOCK_EDGE,
    );
    let seconds = Rect {
        x: cfg::CLOCK_EDGE + w + cfg::SECONDS_GAP,
        y: cfg::SECONDS_TOP,
        w: cfg::SECONDS_W,
        h: cfg::SECONDS_H,
    };
    tag(canvas, seconds, p.pop_a, &at("%S"), cfg::SECONDS_PX);
    let date = at("%A / %d %b").to_lowercase();
    let date_w = canvas.measure(&date, &style(cfg::DATE_PX, true)).w + 2.0 * cfg::DATE_PAD;
    tag(
        canvas,
        Rect {
            x: cfg::DATE_LEFT,
            y: cfg::DATE_TOP,
            w: date_w,
            h: cfg::DATE_H,
        },
        p.pop_b,
        &date,
        cfg::DATE_PX,
    );
    tape(canvas, 10.0, 28.0, -35.0, p.accent);
    (
        seconds.x + seconds.w + cfg::TAG_SHADOW,
        cfg::DATE_TOP + cfg::DATE_H + cfg::TAG_SHADOW,
    )
}

/// This month on a translucent card, under a month tag; today is a pink sticker.
pub fn calendar(canvas: &mut dyn Canvas, year: i32, month: i32, today: i32) -> (f32, f32) {
    use crate::modules::bar::panel::content::date_panel::calendar_cells;
    let p = palette();
    let top = cfg::MONTH_RISE;
    card(
        canvas,
        Rect {
            x: 0.0,
            y: top,
            w: cfg::CALENDAR_W,
            h: cfg::CALENDAR_H,
        },
        cfg::CARD_RADIUS,
    );
    let name = crate::base::wall_clock::format_tm(
        &libc::tm {
            tm_year: year - 1900,
            tm_mon: month,
            tm_mday: 1,
            ..unsafe { std::mem::zeroed() }
        },
        "%B %Y",
    )
    .to_lowercase();
    tag(
        canvas,
        Rect {
            x: cfg::CALENDAR_SIDE,
            y: 0.0,
            w: cfg::MONTH_W,
            h: cfg::MONTH_H,
        },
        p.accent,
        &name,
        cfg::MONTH_PX,
    );
    let cell = (cfg::CALENDAR_W - 2.0 * cfg::CALENDAR_SIDE) / 7.0;
    let column = |i: usize| Rect {
        x: cfg::CALENDAR_SIDE + cell * i as f32,
        y: 0.0,
        w: cell,
        h: 0.0,
    };
    let weekday = style(cfg::WEEKDAY_PX, true);
    for (i, d) in ["m", "t", "w", "t", "f", "s", "s"].into_iter().enumerate() {
        let color = if i >= 5 {
            p.pop_a
        } else {
            with_alpha(p.ink, 0.8)
        };
        centered(
            canvas,
            d,
            &weekday,
            Rect {
                y: top + cfg::WEEKDAY_Y - 15.0,
                h: 30.0,
                ..column(i)
            },
            color,
        );
    }
    for (i, day) in calendar_cells(year, month)
        .iter()
        .enumerate()
        .filter(|(_, d)| d.in_month)
    {
        let row = Rect {
            y: top + cfg::FIRST_ROW_Y + (i / 7) as f32 * cfg::ROW_H - cfg::ROW_H / 2.0,
            h: cfg::ROW_H,
            ..column(i % 7)
        };
        let is_today = day.day == today;
        if is_today {
            let r = Rect {
                x: row.x + (row.w - cfg::TODAY_W) / 2.0,
                y: row.y + (row.h - cfg::TODAY_H) / 2.0,
                w: cfg::TODAY_W,
                h: cfg::TODAY_H,
            };
            let look = StickerStyle {
                outline: p.ink,
                border_width: cfg::OUTLINE,
                shadow: 3.0,
                shadow_color: Some(p.ink),
                ..StickerStyle::default()
            };
            sticker(
                canvas,
                Rect { h: r.h + 3.0, ..r },
                r.h / 2.0,
                p.pop_a,
                &look,
            );
        }
        let row = if is_today {
            Rect {
                h: cfg::TODAY_H,
                y: row.y + (row.h - cfg::TODAY_H) / 2.0,
                ..row
            }
        } else {
            row
        };
        centered(
            canvas,
            &day.day.to_string(),
            &style(cfg::DAY_PX, is_today),
            row,
            p.ink,
        );
    }
    (
        cfg::CALENDAR_W + cfg::SHADOW_DX,
        top + cfg::CALENDAR_H + cfg::SHADOW_DY,
    )
}

pub struct MediaView<'a> {
    pub title: &'a str,
    pub artist: &'a str,
    /// A local cover, decoded by the canvas; `None` shows a note.
    pub cover: Option<&'a str>,
    pub playing: bool,
    pub progress: f32,
}

/// A translucent pill: the round cover ringed by the progress, title, artist and three buttons.
pub fn media(canvas: &mut dyn Canvas, m: &MediaView, regions: &mut Regions) -> (f32, f32) {
    let p = palette();
    card(
        canvas,
        Rect {
            x: 0.0,
            y: 0.0,
            w: cfg::MEDIA_W,
            h: cfg::MEDIA_H,
        },
        cfg::MEDIA_H / 2.0,
    );
    let (cx, cy) = (cfg::MEDIA_H / 2.0, cfg::MEDIA_H / 2.0);
    let ring = cfg::PROGRESS_RADIUS * 2.0 + cfg::PROGRESS_STROKE;
    canvas.ring(
        Rect {
            x: cx - ring / 2.0,
            y: cy - ring / 2.0,
            w: ring,
            h: ring,
        },
        cfg::PROGRESS_STROKE,
        m.progress,
        p.pop_b,
        with_alpha(p.paper, 0.35),
    );
    circle(canvas, cx, cy, cfg::COVER / 2.0, p.ink, 0.0, p.ink);
    let art = cfg::COVER - 2.0 * cfg::COVER_RIM;
    let image = m
        .cover
        .map_or(NO_IMAGE, |path| canvas.thumbnail(path, art as i32));
    let art_r = Rect {
        x: cx - art / 2.0,
        y: cy - art / 2.0,
        w: art,
        h: art,
    };
    if image == NO_IMAGE {
        circle(canvas, cx, cy, art / 2.0, p.surface_alt, 0.0, p.ink);
        centered(canvas, icons::MUSIC_NOTE, &icon_style(36), art_r, p.ink);
    } else {
        canvas.draw_image_rounded(image, art_r, art / 2.0);
        circle(
            canvas,
            cx,
            cy,
            cfg::COVER_HOLE,
            p.paper,
            cfg::OUTLINE,
            p.ink,
        );
    }
    let text_w = cfg::MEDIA_W - cfg::MEDIA_TEXT_X - 30.0;
    let title = TextStyle {
        max_width: text_w as i32,
        ..style(cfg::TITLE_PX, true)
    };
    let artist = TextStyle {
        max_width: text_w as i32,
        ..style(cfg::ARTIST_PX, false)
    };
    canvas.text(m.title, &title, cfg::MEDIA_TEXT_X, cfg::TITLE_Y, p.ink);
    canvas.text(
        m.artist,
        &artist,
        cfg::MEDIA_TEXT_X,
        cfg::ARTIST_Y,
        with_alpha(p.ink, 0.8),
    );
    let middle = if m.playing {
        icons::PLAYER_PAUSE
    } else {
        icons::PLAYER_PLAY
    };
    for (k, (glyph, fill, action)) in [
        (icons::PLAYER_PREV, p.paper, Action::Previous),
        (middle, p.pop_a, Action::PlayPause),
        (icons::PLAYER_NEXT, p.paper, Action::Next),
    ]
    .into_iter()
    .enumerate()
    {
        let bx = cfg::BUTTON_FIRST_X + k as f32 * cfg::BUTTON_STEP;
        let r = cfg::BUTTON / 2.0;
        circle(
            canvas,
            bx + 3.0,
            cfg::BUTTON_Y + 4.0,
            r,
            with_alpha(p.ink, 0.8),
            0.0,
            p.ink,
        );
        circle(canvas, bx, cfg::BUTTON_Y, r, fill, cfg::OUTLINE, p.ink);
        let hit = Rect {
            x: bx - r,
            y: cfg::BUTTON_Y - r,
            w: cfg::BUTTON,
            h: cfg::BUTTON,
        };
        centered(canvas, glyph, &icon_style(cfg::BUTTON_ICON_PX), hit, p.ink);
        regions.push((hit, action));
    }
    (cfg::MEDIA_W + cfg::SHADOW_DX, cfg::MEDIA_H + cfg::SHADOW_DY)
}

/// One gauge: its label, `0..1` (negative when unknown) and colour.
pub struct Gauge {
    pub label: &'static str,
    pub value: f32,
    pub color: Color,
}

/// Round translucent badges, each a ring gauge with its percent and a label tag.
pub fn sysmon(canvas: &mut dyn Canvas, gauges: &[Gauge]) -> (f32, f32) {
    let p = palette();
    let half = cfg::BADGE / 2.0;
    for (i, g) in gauges.iter().enumerate() {
        let (cx, cy) = (half + i as f32 * (cfg::BADGE + cfg::BADGE_GAP), half);
        circle(
            canvas,
            cx + 2.0,
            cy + 4.0,
            half,
            Color::default(),
            cfg::OUTLINE,
            with_alpha(p.ink, cfg::SHADOW_ALPHA),
        );
        circle(
            canvas,
            cx,
            cy,
            half,
            with_alpha(p.paper, cfg::FACE_ALPHA),
            cfg::OUTLINE,
            p.ink,
        );
        let d = cfg::BADGE - 2.0 * cfg::GAUGE_INSET + cfg::GAUGE_STROKE;
        canvas.ring(
            Rect {
                x: cx - d / 2.0,
                y: cy - d / 2.0,
                w: d,
                h: d,
            },
            cfg::GAUGE_STROKE,
            g.value.max(0.0),
            g.color,
            with_alpha(p.ink, 0.25),
        );
        let value = if g.value < 0.0 {
            "--".to_string()
        } else {
            format!("{:.0}", g.value * 100.0)
        };
        centered(
            canvas,
            &value,
            &style(cfg::BADGE_VALUE_PX, true),
            Rect {
                x: cx - half,
                y: cy - half - 2.0,
                w: cfg::BADGE,
                h: cfg::BADGE,
            },
            p.ink,
        );
        tag(
            canvas,
            Rect {
                x: cx - cfg::LABEL_W / 2.0,
                y: cy + half - 12.0,
                w: cfg::LABEL_W,
                h: cfg::LABEL_H,
            },
            g.color,
            g.label,
            cfg::LABEL_PX,
        );
    }
    let n = gauges.len() as f32;
    (
        n * cfg::BADGE + (n - 1.0).max(0.0) * cfg::BADGE_GAP + cfg::SHADOW_DX,
        cfg::BADGE - 12.0 + cfg::LABEL_H + cfg::TAG_SHADOW,
    )
}

/// The upright box a `w` × `h` box covers once turned `deg` degrees about its centre.
fn turned(w: f32, h: f32, deg: f32) -> (f32, f32) {
    let (s, c) = deg.to_radians().sin_cos();
    (w * c.abs() + h * s.abs(), w * s.abs() + h * c.abs())
}

/// An image in a thick paper frame with an ink outline and shadow, tilted a little.
pub fn sticker_photo(canvas: &mut dyn Canvas, path: &str, w: f32, h: f32) -> (f32, f32) {
    let p = palette();
    let frame = (w + 2.0 * cfg::FRAME, h + 2.0 * cfg::FRAME);
    let size = turned(
        frame.0 + cfg::SHADOW_DX,
        frame.1 + cfg::SHADOW_DY,
        cfg::STICKER_TILT,
    );
    let r = Rect {
        x: (size.0 - frame.0) / 2.0,
        y: (size.1 - frame.1) / 2.0,
        w: frame.0,
        h: frame.1,
    };
    canvas.begin_group(
        r,
        GroupOptions {
            rotation: cfg::STICKER_TILT,
            ..GroupOptions::default()
        },
    );
    let local = Rect {
        x: 0.0,
        y: 0.0,
        ..r
    };
    canvas.rounded(
        Rect {
            x: cfg::SHADOW_DX,
            y: cfg::SHADOW_DY,
            ..local
        },
        cfg::FRAME_RADIUS,
        with_alpha(p.ink, 0.9),
        0.0,
        p.ink,
    );
    canvas.rounded(local, cfg::FRAME_RADIUS, p.paper, cfg::OUTLINE, p.ink);
    let photo = Rect {
        x: cfg::FRAME,
        y: cfg::FRAME,
        w,
        h,
    };
    let image = if path.is_empty() {
        NO_IMAGE
    } else {
        canvas.thumbnail(path, w.max(h).ceil() as i32)
    };
    let natural = if image == NO_IMAGE {
        Default::default()
    } else {
        canvas.image_size(image)
    };
    if natural.w > 0.0 && natural.h > 0.0 {
        // Cropped to fill: the thumbnail is a square cover crop, scaled to the longer side.
        let k = (w / natural.w).max(h / natural.h);
        let (iw, ih) = (natural.w * k, natural.h * k);
        canvas.begin_group(
            photo,
            GroupOptions {
                clip: true,
                ..GroupOptions::default()
            },
        );
        canvas.draw_image_rounded(
            image,
            Rect {
                x: (w - iw) / 2.0,
                y: (h - ih) / 2.0,
                w: iw,
                h: ih,
            },
            cfg::PHOTO_RADIUS,
        );
        canvas.end_group();
    } else {
        canvas.rounded(photo, cfg::PHOTO_RADIUS, p.surface_alt, 0.0, p.ink);
        centered(canvas, icons::WALLPAPER, &icon_style(40), photo, p.text_dim);
    }
    canvas.end_group();
    size
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::recording_canvas::{OpKind, RecordingCanvas};

    fn faces(canvas: &RecordingCanvas) -> Vec<f32> {
        canvas
            .ops
            .iter()
            .filter(|o| o.kind == OpKind::Rounded && o.border_width == cfg::OUTLINE)
            .map(|o| o.color.a)
            .collect()
    }

    #[test]
    fn media_buttons_and_face() {
        let mut canvas = RecordingCanvas::default();
        let mut regions = Regions::new();
        let view = MediaView {
            title: "Song",
            artist: "Band",
            cover: None,
            playing: true,
            progress: 0.4,
        };
        assert_eq!(
            media(&mut canvas, &view, &mut regions),
            (cfg::MEDIA_W + cfg::SHADOW_DX, cfg::MEDIA_H + cfg::SHADOW_DY)
        );
        let actions: Vec<Action> = regions.iter().map(|r| r.1).collect();
        assert_eq!(actions, [Action::Previous, Action::PlayPause, Action::Next]);
        assert!(
            regions
                .iter()
                .all(|(r, _)| r.w == cfg::BUTTON && r.x + r.w <= cfg::MEDIA_W),
            "touch-sized and inside the pill"
        );
        assert_eq!(
            faces(&canvas)[0],
            cfg::FACE_ALPHA,
            "the pill's face is see-through"
        );
        assert!(
            canvas
                .ops
                .iter()
                .any(|o| o.kind == OpKind::Ring && o.value == 0.4),
            "the progress ring"
        );
        assert!(
            canvas
                .ops
                .iter()
                .any(|o| o.kind == OpKind::Text && o.text == icons::PLAYER_PAUSE),
            "playing shows pause"
        );
        assert!(
            canvas
                .ops
                .iter()
                .any(|o| o.kind == OpKind::Text && o.text == icons::MUSIC_NOTE),
            "no cover shows a note"
        );
    }

    #[test]
    fn calendar_marks_today() {
        let mut canvas = RecordingCanvas::default();
        let size = calendar(&mut canvas, 2026, 11, 9);
        assert_eq!(
            size,
            (
                cfg::CALENDAR_W + cfg::SHADOW_DX,
                cfg::MONTH_RISE + cfg::CALENDAR_H + cfg::SHADOW_DY
            )
        );
        assert_eq!(
            faces(&canvas)[0],
            cfg::FACE_ALPHA,
            "the card's face is see-through"
        );
        let days: Vec<&str> = canvas
            .ops
            .iter()
            .filter(|o| o.kind == OpKind::Text && o.text.parse::<u32>().is_ok())
            .map(|o| o.text.as_str())
            .collect();
        assert_eq!(
            (days.first(), days.last(), days.len()),
            (Some(&"1"), Some(&"31"), 31),
            "December's 31 days, nothing from the months around it"
        );
        let pink = palette().pop_a;
        assert_eq!(
            canvas
                .ops
                .iter()
                .filter(|o| o.kind == OpKind::Rounded && o.color == pink && o.rect.w < 50.0)
                .count(),
            1,
            "one today sticker"
        );
        assert!(
            canvas
                .ops
                .iter()
                .any(|o| o.kind == OpKind::Text && o.text == "december 2026"),
            "the month tag"
        );
    }

    #[test]
    fn sysmon_badges() {
        let mut canvas = RecordingCanvas::default();
        let p = palette();
        let gauges = [
            Gauge {
                label: "cpu",
                value: 0.23,
                color: p.pop_a,
            },
            Gauge {
                label: "gpu",
                value: -1.0,
                color: p.accent,
            },
        ];
        let (w, _) = sysmon(&mut canvas, &gauges);
        assert_eq!(w, 2.0 * cfg::BADGE + cfg::BADGE_GAP + cfg::SHADOW_DX);
        let texts: Vec<&str> = canvas
            .ops
            .iter()
            .filter(|o| o.kind == OpKind::Text)
            .map(|o| o.text.as_str())
            .collect();
        assert!(
            texts.contains(&"23") && texts.contains(&"--") && texts.contains(&"cpu"),
            "{texts:?}"
        );
        assert_eq!(
            canvas.ops.iter().filter(|o| o.kind == OpKind::Ring).count(),
            2
        );
    }

    #[test]
    fn clock_and_sticker() {
        let mut canvas = RecordingCanvas::default();
        let tm = libc::tm {
            tm_hour: 21,
            tm_min: 5,
            tm_sec: 9,
            tm_mday: 9,
            tm_mon: 11,
            tm_year: 126,
            tm_wday: 3,
            ..unsafe { std::mem::zeroed() }
        };
        let (w, h) = clock(&mut canvas, &tm);
        assert!(w > 0.0 && h == cfg::DATE_TOP + cfg::DATE_H + cfg::TAG_SHADOW);
        let texts: Vec<&str> = canvas
            .ops
            .iter()
            .filter(|o| o.kind == OpKind::Text)
            .map(|o| o.text.as_str())
            .collect();
        assert_eq!(
            texts.iter().filter(|t| **t == "21:05").count(),
            17,
            "16 ink copies for the edge, then the face"
        );
        assert!(
            texts.contains(&"09") && texts.contains(&"wednesday / 09 dec"),
            "{texts:?}"
        );

        let mut canvas = RecordingCanvas::default();
        let (w, h) = sticker_photo(&mut canvas, "", 200.0, 100.0);
        assert!(
            w > 200.0 + 2.0 * cfg::FRAME && h > 100.0 + 2.0 * cfg::FRAME,
            "the tilt widens the box"
        );
        assert!(
            canvas
                .ops
                .iter()
                .any(|o| o.kind == OpKind::Text && o.text == icons::WALLPAPER),
            "no image, a placeholder"
        );
    }
}
