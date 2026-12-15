//! Draws the settings card: the scroll, the header, and the tile menu or the page of a tab.

use super::model::{Act, BAR_LANES, BarLane, Field, Model, ProfileSet, Tab, bar_lane_names, drop_index, field_text};
use super::pane::{DropEntry, ICON_STYLE, Pane, SMALL_STYLE, TEXT_STYLE, TRANSPARENT};
use super::wallpaper_columns::{wallpaper_chips, wallpaper_columns_panel};
use crate::config::settings::{BarStyle, Config, MonitorOverride, PaletteSource, RainMode, VisualizerShape};
use crate::config::settings_config as cfg;
use crate::modules::bar::model::zones::slot_label;
use crate::render::canvas::{Canvas, FontFamily, GroupOptions, NO_IMAGE, TextStyle};
use crate::render::field_view::FieldDraw;
use crate::render::geometry::Rect;
use crate::render::icons;
use crate::render::scroll::{
    ScrollEntry, ScrollMetrics, paint_scroll, scroll_bounds, scroll_geometry, scroll_slide_offset,
};
use crate::render::sticker::{StickerStyle, selectable, sticker};
use crate::render::text_input::InputFrame;
use crate::render::theme::palette;
use crate::render::tokens::{WHITE, metrics, with_alpha};
use crate::service::wallpaper::{WallpaperSlot, wallpaper_animated_for, wallpaper_lock_custom_for};

const TITLE_STYLE: TextStyle =
    TextStyle { family: FontFamily::Text, px: cfg::TITLE_PX, bold: true, max_width: 0, wrap: false };
const BIG_ICON_STYLE: TextStyle =
    TextStyle { family: FontFamily::Icon, px: cfg::MENU_ICON_PX, bold: false, max_width: 0, wrap: false };

/// What the menu page shows about the user.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Art {
    pub user_name: String,
    pub uptime: String,
    /// The avatar image; empty draws a glyph.
    pub face: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Frame {
    pub caret: Rect,
    /// The focused field: its hit rect and where its text sits.
    pub input: Option<(Rect, InputFrame)>,
    pub panel: Rect,
}

fn toggle_switch(pane: &mut Pane, x: f32, y: f32, on: bool, act: Act, a: i32, b: i32) {
    let p = palette();
    let track = Rect { x, y, w: cfg::TOGGLE_WIDTH, h: cfg::TOGGLE_HEIGHT };
    pane.selectable(track, on, p.surface_alt);
    let knob_x =
        if on { x + cfg::TOGGLE_WIDTH - cfg::TOGGLE_KNOB - cfg::TOGGLE_KNOB_INSET } else { x + cfg::TOGGLE_KNOB_INSET };
    let knob = Rect {
        x: knob_x,
        y: y + (cfg::TOGGLE_HEIGHT - cfg::TOGGLE_KNOB) / 2.0,
        w: cfg::TOGGLE_KNOB,
        h: cfg::TOGGLE_KNOB,
    };
    pane.rounded(knob, metrics::RADIUS_WIDGET.min(cfg::TOGGLE_KNOB / 2.0), p.text, 0.0, TRANSPARENT);
    pane.region(track, act, a, b);
}

#[allow(clippy::too_many_arguments)]
fn toggle_row(
    pane: &mut Pane,
    x: f32,
    y: f32,
    w: f32,
    label: &str,
    value: bool,
    act: Act,
    a: i32,
    b: i32,
    tiled: bool,
) -> f32 {
    let p = palette();
    let h = if tiled { cfg::TILE_HEIGHT } else { cfg::TOGGLE_HEIGHT };
    let inset = if tiled { cfg::TILE_MARGIN } else { 0.0 };
    if tiled {
        pane.chip(Rect { x, y, w, h }, p.surface);
    }
    let color = if tiled { with_alpha(p.text, cfg::LABEL_OPACITY) } else { p.text };
    pane.left(label, &TEXT_STYLE, x + inset, Rect { x, y, w, h }, color);
    toggle_switch(pane, x + w - inset - cfg::TOGGLE_WIDTH, y + (h - cfg::TOGGLE_HEIGHT) / 2.0, value, act, a, b);
    h
}

#[allow(clippy::too_many_arguments)]
fn tiles(pane: &mut Pane, x: f32, y: f32, w: f32, labels: &[&str], active: usize, act: Act, b: i32) {
    let count = labels.len() as f32;
    let tile_w = (w - cfg::SELECTOR_SPACING * (count - 1.0)) / count;
    let mut cx = x;
    for (i, label) in labels.iter().enumerate() {
        let r = Rect { x: cx, y, w: tile_w, h: cfg::SELECTOR_HEIGHT };
        pane.selectable(r, i == active, palette().surface);
        pane.centered(label, &TEXT_STYLE, r, palette().text);
        pane.region(r, act, i as i32, b);
        cx += tile_w + cfg::SELECTOR_SPACING;
    }
}

fn monitor_row(pane: &mut Pane, x: f32, y: f32, w: f32, selected: &str, act: Act, id: i32) {
    let mut entries = vec![DropEntry { label: "Default".into(), a: -1, b: 0 }];
    let mut active = 0;
    for (i, name) in pane.model.monitors().iter().enumerate() {
        if name == selected {
            active = entries.len();
        }
        entries.push(DropEntry { label: name.clone(), a: i as i32, b: 0 });
    }
    let current = entries[active].label.clone();
    pane.dropdown(Rect { x, y, w, h: cfg::TILE_HEIGHT }, id, "Display", &current, entries, Some(active), act);
}

fn number_field(pane: &mut Pane, r: Rect, field: Field, value: &str) {
    let p = palette();
    let focused = pane.model.focused() == field;
    pane.control(r, metrics::RADIUS_WIDGET, if focused { p.pop_b } else { p.field_bg });
    if focused {
        let draw = FieldDraw {
            x: r.x + cfg::FIELD_INSET,
            center_y: r.y + r.h / 2.0,
            caret_height: r.h - 10.0,
            caret_width: 1.5,
            caret_gap: 2.0,
            color: pane.fade(p.text),
            ..FieldDraw::new(TEXT_STYLE)
        };
        let chars = ((r.w - 2.0 * cfg::FIELD_INSET) / pane.canvas.advance(&TEXT_STYLE)).max(1.0) as usize;
        pane.input = Some((r, pane.model.input_mut().draw(pane.canvas, draw, chars)));
    } else {
        pane.left(value, &TEXT_STYLE, r.x + cfg::FIELD_INSET, r, p.text);
    }
    pane.region(r, Act::FieldFocus, field as i32, 0);
}

fn reset_icon(pane: &mut Pane, x: f32, y_center: f32, act: Act, a: i32, b: i32) {
    let r = Rect { x, y: y_center - cfg::RESET_ICON_SIZE / 2.0, w: cfg::RESET_ICON_SIZE, h: cfg::RESET_ICON_SIZE };
    let size = pane.canvas.measure(icons::REFRESH, &ICON_STYLE);
    let color = pane.fade(palette().text_dim);
    pane.canvas.text(icons::REFRESH, &ICON_STYLE, r.x + (r.w - size.w) / 2.0, r.y + (r.h - size.h) / 2.0, color);
    pane.region(r, act, a, b);
}

fn bar_tab(pane: &mut Pane, x: f32, y: f32, w: f32) {
    let config = pane.config;
    let selected = pane.model.bar_monitor().to_string();
    let o = if selected.is_empty() { None } else { config.monitor_overrides.get(&selected) };
    let Some(mut y) = monitor_scope(
        pane,
        x,
        y,
        w,
        &selected,
        Act::BarMonitor,
        Act::ToggleBarOverride,
        o.is_some_and(|o| o.bar_override),
    ) else {
        return;
    };
    // Past `monitor_scope` a selected monitor is overridden, so `o` holds its values.
    let value = |default: bool, field: fn(&MonitorOverride) -> bool| o.map_or(default, field);
    let mut row = |pane: &mut Pane, label: &str, on: bool, act: Act| {
        y += toggle_row(pane, x, y, w, label, on, act, 0, 0, true) + cfg::GROUP_SPACING;
    };
    let disabled = value(config.bar_disabled, |o| o.bar_disabled);
    row(pane, "Disable Bar", disabled, Act::ToggleBarDisabled);
    if disabled {
        return;
    }
    row(pane, "Autohide", value(config.autohide, |o| o.autohide), Act::ToggleAutohide);
    row(pane, "Expand Widgets", value(config.expand_widgets, |o| o.expand_widgets), Act::ToggleExpandWidgets);
    y += section_label(pane, "Style", x, y);
    let labels: Vec<&str> = BarStyle::ALL.iter().map(|s| s.label()).collect();
    let active = BarStyle::ALL.iter().position(|&s| s == config.bar_style).unwrap_or(0);
    tiles(pane, x, y, w, &labels, active, Act::BarStyle, 0);
    y += cfg::SELECTOR_HEIGHT + cfg::GROUP_SPACING;
    y += section_label(pane, "Layout", x, y);
    reset_icon(pane, x + w - cfg::RESET_ICON_SIZE, y - cfg::SECTION_HEIGHT / 2.0, Act::BarLayoutReset, 0, 0);
    bar_lanes(pane, x, y, w);
}

/// The left, centre, right and off lanes of bar slot chips; a chip is dragged between them.
fn bar_lanes(pane: &mut Pane, x: f32, mut y: f32, w: f32) {
    const TITLES: [&str; BAR_LANES] = ["Left", "Center", "Right", "Off"];
    let p = palette();
    let drag = pane.model.bar_drag().cloned();
    let chip_x = x + cfg::LANE_LABEL_WIDTH;
    let chip_right = x + w - cfg::LANE_PAD;
    for (lane, title) in TITLES.into_iter().enumerate() {
        // Wrapped onto as many rows as the chips need.
        let (mut cx, mut cy) = (chip_x, y + cfg::LANE_PAD);
        let mut chips = Vec::new();
        for name in bar_lane_names(pane.config, lane) {
            let cw = pane.canvas.measure(slot_label(&name), &SMALL_STYLE).w + 2.0 * cfg::BAR_CHIP_PAD;
            if cx > chip_x && cx + cw > chip_right {
                (cx, cy) = (chip_x, cy + cfg::BAR_CHIP_HEIGHT + cfg::BAR_CHIP_GAP);
            }
            chips.push((name, Rect { x: cx, y: cy, w: cw, h: cfg::BAR_CHIP_HEIGHT }));
            cx += cw + cfg::BAR_CHIP_GAP;
        }
        let h = cy + cfg::BAR_CHIP_HEIGHT + cfg::LANE_PAD - y;
        let lane_box = BarLane { rect: Rect { x, y, w, h }, chips };
        let rect = lane_box.rect;
        // The lanes of this frame are not stored yet, so the drop target is found here.
        let over = drag.as_ref().filter(|d| lane_box.contains(d.at.0, d.at.1));
        pane.selectable(rect, over.is_some(), p.surface);
        pane.left(title, &TEXT_STYLE, x + cfg::TILE_MARGIN, rect, with_alpha(p.text, cfg::LABEL_OPACITY));
        if lane_box.chips.is_empty() {
            let hint = if lane == BAR_LANES - 1 { "Drag here to hide" } else { "Empty" };
            pane.left(hint, &SMALL_STYLE, chip_x, rect, p.text_dim);
        }
        for (i, (name, r)) in lane_box.chips.iter().enumerate() {
            let lifted = drag.as_ref().is_some_and(|d| d.name == *name);
            let alpha = if lifted { cfg::DRAG_SOURCE_OPACITY } else { 1.0 };
            pane.chip(*r, with_alpha(p.field_bg, p.field_bg.a * alpha));
            pane.centered(slot_label(name), &SMALL_STYLE, *r, with_alpha(p.text, alpha));
            pane.region(*r, Act::BarChip, lane as i32, i as i32);
        }
        if let Some(d) = over {
            let others = lane_box.others(&d.name);
            let at = drop_index(&others, d.at.0, d.at.1);
            let mark = match (others.get(at), at.checked_sub(1).and_then(|i| others.get(i))) {
                (Some(next), _) => Rect { x: next.x - cfg::BAR_CHIP_GAP / 2.0, ..*next },
                (None, Some(last)) => Rect { x: last.x + last.w + cfg::BAR_CHIP_GAP / 2.0, ..*last },
                (None, None) => Rect { x: chip_x, y: y + cfg::LANE_PAD, w: 0.0, h: cfg::BAR_CHIP_HEIGHT },
            };
            pane.rect(Rect { x: mark.x - cfg::DROP_MARK_WIDTH / 2.0, w: cfg::DROP_MARK_WIDTH, ..mark }, p.accent);
        }
        pane.model.add_bar_lane(lane_box);
        y += h + cfg::ROW_GAP;
    }
    if let Some(d) = drag {
        let label = slot_label(&d.name);
        let cw = pane.canvas.measure(label, &SMALL_STYLE).w + 2.0 * cfg::BAR_CHIP_PAD;
        let r = Rect { x: d.at.0 - d.grab.0, y: d.at.1 - d.grab.1, w: cw, h: cfg::BAR_CHIP_HEIGHT };
        pane.chip(r, p.pop_b);
        pane.centered(label, &SMALL_STYLE, r, p.text);
    }
}

fn section_label(pane: &mut Pane, label: &str, x: f32, y: f32) -> f32 {
    pane.text(label, &SMALL_STYLE, x, y, palette().text_dim);
    cfg::SECTION_HEIGHT
}

/// The display dropdown and, for a monitor, its override switch; the `y` below them, or `None`
/// when the monitor is not overridden and the page stops there.
#[allow(clippy::too_many_arguments)]
fn monitor_scope(
    pane: &mut Pane,
    x: f32,
    mut y: f32,
    w: f32,
    selected: &str,
    pick: Act,
    toggle: Act,
    overridden: bool,
) -> Option<f32> {
    monitor_row(pane, x, y, w, selected, pick, 2);
    y += cfg::TILE_HEIGHT + cfg::ROW_GAP;
    if selected.is_empty() {
        return Some(y);
    }
    y += toggle_row(pane, x, y, w, "Override default settings", overridden, toggle, 0, 0, false) + cfg::ROW_GAP;
    overridden.then_some(y)
}

fn displays_tab(pane: &mut Pane, x: f32, y: f32, w: f32) {
    let config = pane.config;
    let selected = pane.model.displays_monitor().to_string();
    let is_default = selected.is_empty();
    let o: Option<&MonitorOverride> = if is_default { None } else { config.monitor_overrides.get(&selected) };
    let Some(mut y) = monitor_scope(
        pane,
        x,
        y,
        w,
        &selected,
        Act::DisplaysMonitor,
        Act::ToggleOverride,
        o.is_some_and(|o| o.enabled),
    ) else {
        return;
    };
    // Shown only for the defaults or an enabled override, so `o` is present when not default.
    let value = |defaults: bool, field: fn(&MonitorOverride) -> bool| match o {
        Some(o) if !is_default => field(o),
        _ => defaults,
    };
    y += section_label(pane, "Overlays", x, y);
    let mut row = |pane: &mut Pane, label: &str, on: bool, act: Act| {
        y += toggle_row(pane, x, y, w, label, on, act, 0, 0, true) + cfg::GROUP_SPACING;
    };
    row(pane, "OSD", value(config.default_osd, |o| o.osd), Act::ToggleOsd);
    row(pane, "Notifications", value(config.default_notifications, |o| o.notifications), Act::ToggleNotifications);
    y += cfg::ROW_GAP;
    y += section_label(pane, "Lock", x, y);
    let on = value(config.default_lock, |o| o.lock);
    toggle_row(pane, x, y, w, "Lock screen", on, Act::ToggleLock, 0, 0, true);
}

fn rain_tab(pane: &mut Pane, x: f32, mut y: f32, w: f32) -> f32 {
    let top = y;
    let rain = pane.config.rain.clone();
    tiles(pane, x, y, w, &["Matrix", "Stiletto"], usize::from(rain.mode != RainMode::Matrix), Act::RainMode, 0);
    y += cfg::SELECTOR_HEIGHT + cfg::ROW_GAP;
    y += toggle_row(pane, x, y, w, "Asynchronous fall speed", rain.async_speed, Act::RainAsync, 0, 0, true)
        + cfg::ROW_GAP;
    y - top
}

const KNOBS: [(Field, &str); 6] = [
    (Field::VisualizerFps, "Target framerate"),
    (Field::VisualizerThin, "Particle grid density"),
    (Field::VisualizerSize, "Particle size"),
    (Field::VisualizerComplexity, "Fractal complexity"),
    (Field::VisualizerGlowDirections, "Glow directions"),
    (Field::VisualizerGlowQuality, "Glow quality"),
];

fn visualizer_tab(pane: &mut Pane, x: f32, mut y: f32, w: f32) -> f32 {
    let p = palette();
    let top = y;
    let config = pane.config;
    let shape = config.visualizer.visualizer_shape;
    tiles(pane, x, y, w, &["Bar", "Sphere"], usize::from(shape != VisualizerShape::Bar), Act::VisualizerShape, 0);
    y += cfg::SELECTOR_HEIGHT + cfg::ROW_GAP;
    if shape != VisualizerShape::Sphere {
        return y - top;
    }
    let defaults = Config::default();
    for (field, label) in KNOBS {
        let h = cfg::TILE_HEIGHT;
        pane.chip(Rect { x, y, w, h }, p.surface);
        pane.left(
            label,
            &TEXT_STYLE,
            x + cfg::TILE_MARGIN,
            Rect { x, y, w, h },
            with_alpha(p.text, cfg::LABEL_OPACITY),
        );
        let field_x = x + w - cfg::TILE_MARGIN - cfg::NUMBER_FIELD_WIDTH;
        let reset_x = field_x - cfg::TILE_SPACING - cfg::RESET_ICON_SIZE;
        let value = field_text(config, field);
        number_field(
            pane,
            Rect { x: field_x, y: y + (h - cfg::FIELD_HEIGHT) / 2.0, w: cfg::NUMBER_FIELD_WIDTH, h: cfg::FIELD_HEIGHT },
            field,
            &value,
        );
        if value != field_text(&defaults, field) {
            reset_icon(pane, reset_x, y + h / 2.0, Act::VisualizerReset, field as i32, 0);
        }
        y += h + cfg::ROW_GAP;
    }
    y - top
}

fn ambient_tab(pane: &mut Pane, x: f32, mut y: f32, w: f32) {
    y += section_label(pane, "Rain", x, y);
    y += rain_tab(pane, x, y, w);
    y += section_label(pane, "Visualizer", x, y);
    visualizer_tab(pane, x, y, w);
}

fn general_tab(pane: &mut Pane, x: f32, y: f32, w: f32) {
    toggle_row(pane, x, y, w, "Disable Animations", pane.config.animations_disabled, Act::AnimationDisable, 0, 0, true);
}

/// The saved-profile drop-down, then the name field with Save and Delete; returns the height used.
fn profile_rows(pane: &mut Pane, set: ProfileSet, x: f32, y: f32, w: f32) -> f32 {
    let p = palette();
    let slot_flag = set as i32;
    let name = pane.model.profile_name(set).to_string();
    let names = set.names(pane.config);
    let saved = names.iter().position(|n| *n == name);
    let entries =
        names.iter().enumerate().map(|(i, n)| DropEntry { label: n.clone(), a: i as i32, b: slot_flag }).collect();
    let current = if names.is_empty() {
        "None saved"
    } else if saved.is_some() {
        &name
    } else {
        "\u{2014}"
    };
    pane.dropdown(
        Rect { x, y, w, h: cfg::TILE_HEIGHT },
        5 + slot_flag,
        "Profile",
        current,
        entries,
        saved,
        Act::ProfileLoad,
    );

    let row_y = y + cfg::TILE_HEIGHT + cfg::ROW_GAP;
    let button_w = |pane: &mut Pane, label: &str| pane.canvas.measure(label, &TEXT_STYLE).w + 20.0;
    let save_w = button_w(pane, "Save");
    let delete_w = if saved.is_some() { button_w(pane, "Delete") + 6.0 } else { 0.0 };
    let field = set.field();
    let field_rect = Rect { x, y: row_y, w: w - save_w - delete_w - 6.0, h: cfg::FIELD_HEIGHT };
    number_field(pane, field_rect, field, &name);
    if name.is_empty() && pane.model.focused() != field {
        pane.left("Profile name", &TEXT_STYLE, field_rect.x + cfg::FIELD_INSET, field_rect, p.text_dim);
    }
    let save = Rect { x: field_rect.x + field_rect.w + 6.0, y: row_y, w: save_w, h: cfg::FIELD_HEIGHT };
    pane.selectable(save, false, p.pop_b);
    pane.centered("Save", &TEXT_STYLE, save, p.text);
    pane.region(save, Act::ProfileSave, 0, slot_flag);
    if saved.is_some() {
        let delete = Rect { x: save.x + save.w + 6.0, y: row_y, w: delete_w - 6.0, h: cfg::FIELD_HEIGHT };
        pane.chip(delete, p.critical_container);
        pane.centered("Delete", &TEXT_STYLE, delete, p.text);
        pane.region(delete, Act::ProfileDelete, 0, slot_flag);
    }
    cfg::TILE_HEIGHT + cfg::ROW_GAP + cfg::ROW_HEIGHT
}

fn wallpaper_tab(pane: &mut Pane, x: f32, mut y: f32, w: f32, bottom: f32) {
    let p = palette();
    let config = pane.config;
    let slot = pane.model.desktop_slot();
    let animated = slot == WallpaperSlot::Animated;
    y += profile_rows(pane, if animated { ProfileSet::Animated } else { ProfileSet::Still }, x, y, w);

    let toggles: Vec<(&str, bool, Act)> = vec![
        ("Use Default Wallpaper", config.default_wallpaper, Act::WallpaperDefault),
        ("Enable animated wallpaper", animated, Act::WallpaperAnimated),
    ];

    let count = (toggles.len() + 1) as f32;
    let share = (w - cfg::TILE_SPACING * (count - 1.0)) / count;
    let mut equal = true;
    let mut natural = 0.0;
    let mut needs = Vec::new();
    for (label, _, _) in &toggles {
        let need =
            pane.canvas.measure(label, &TEXT_STYLE).w + 2.0 * cfg::TILE_MARGIN + cfg::TILE_SPACING + cfg::TOGGLE_WIDTH;
        needs.push(need);
        natural += need + cfg::TILE_SPACING;
        equal = equal && need <= share;
    }
    let inline_row = !toggles.is_empty() && (if equal { share } else { w - natural }) >= cfg::DISPLAY_TILE_MIN_WIDTH;

    if !inline_row {
        for (label, value, act) in &toggles {
            y += toggle_row(pane, x, y, w, label, *value, *act, 0, 0, true) + cfg::ROW_GAP;
        }
        y = wallpaper_columns_panel(pane, slot, x, y, w, bottom, None);
    } else {
        let mut cx = x;
        for (i, (label, value, act)) in toggles.iter().enumerate() {
            let tile_w = if equal { share } else { needs[i] };
            toggle_row(pane, cx, y, tile_w, label, *value, *act, 0, 0, true);
            cx += tile_w + cfg::TILE_SPACING;
        }
        let display = Rect { x: cx, y, w: x + w - cx, h: cfg::TILE_HEIGHT };
        y = wallpaper_columns_panel(pane, slot, x, y + cfg::TILE_HEIGHT + cfg::ROW_GAP, w, bottom, Some(display));
    }
    let picker = pane.model.picker(slot);
    if animated && !picker.files.is_empty() && pane.model.cpu_fallback(&picker.region, picker.column) {
        y += cfg::ROW_GAP;
        let warning = "Warning: Animated wallpaper is running on CPU.";
        let size = pane.canvas.measure(warning, &TEXT_STYLE);
        let h = size.h + cfg::WARNING_PAD * 2.0;
        pane.chip(Rect { x, y, w, h }, p.critical_container);
        pane.text(warning, &TEXT_STYLE, x + cfg::WARNING_PAD, y + (h - size.h) / 2.0, p.text);
    }
}

fn palette_tab(pane: &mut Pane, x: f32, mut y: f32, w: f32) {
    let config = pane.config;
    let region = config.palette_source == PaletteSource::RegionCapture;
    let sources = vec![
        DropEntry { label: "Default".into(), a: 0, b: 0 },
        DropEntry { label: "Region capture".into(), a: 1, b: 0 },
    ];
    let selected = usize::from(region);
    let current = sources[selected].label.clone();
    pane.dropdown(
        Rect { x, y, w, h: cfg::TILE_HEIGHT },
        2,
        "Palette",
        &current,
        sources,
        Some(selected),
        Act::PaletteSource,
    );
    if !region {
        return;
    }
    y += cfg::TILE_HEIGHT + cfg::ROW_GAP;
    let slot = pane.model.desktop_slot();
    let mut entries = vec![DropEntry { label: "Auto".into(), a: -1, b: 0 }];
    let mut selected = 0;
    for chip in wallpaper_chips(pane.model, slot) {
        if pane.model.monitors()[chip.monitor] == config.capture_monitor && chip.column == config.capture_column {
            selected = entries.len();
        }
        entries.push(DropEntry { label: chip.label, a: chip.monitor as i32, b: chip.column });
    }
    let current = entries[selected].label.clone();
    pane.dropdown(
        Rect { x, y, w, h: cfg::TILE_HEIGHT },
        1,
        "Region Capture",
        &current,
        entries,
        Some(selected),
        Act::CapturePick,
    );
}

fn lock_tab(pane: &mut Pane, x: f32, mut y: f32, w: f32, bottom: f32) {
    let config = pane.config;
    let monitor = pane.model.lock_monitor().to_string();
    if pane.model.monitors().len() > 1 {
        let names = pane.model.monitors().to_vec();
        let active = names.iter().position(|n| *n == monitor);
        let lock_flag = (WallpaperSlot::Lock as i32) << 8;
        let entries = names
            .iter()
            .enumerate()
            .map(|(i, name)| DropEntry { label: name.clone(), a: i as i32, b: lock_flag })
            .collect();
        let row = Rect { x, y, w, h: cfg::TILE_HEIGHT };
        pane.dropdown(row, 3, "Display", &monitor, entries, active, Act::WallpaperRegion);
        y += cfg::TILE_HEIGHT + cfg::ROW_GAP;
    }
    let custom = wallpaper_lock_custom_for(config, &monitor);
    tiles(pane, x, y, w, &["Auto", "Custom"], usize::from(custom), Act::LockWallpaperMode, 0);
    y += cfg::SELECTOR_HEIGHT + cfg::ROW_GAP;
    if !custom {
        return;
    }
    y += profile_rows(pane, ProfileSet::Lock, x, y, w);
    y +=
        toggle_row(pane, x, y, w, "Use Default Wallpaper", config.default_wallpaper, Act::WallpaperDefault, 0, 0, true)
            + cfg::ROW_GAP;
    wallpaper_columns_panel(pane, WallpaperSlot::Lock, x, y, w, bottom, None);
}

/// The widget layout profiles, and which outputs have widgets now.
fn widgets_tab(pane: &mut Pane, x: f32, mut y: f32, w: f32) {
    let p = palette();
    y += profile_rows(pane, ProfileSet::Widgets, x, y, w) + cfg::ROW_GAP;
    let config = pane.config;
    let lines: Vec<String> = if config.desktop_widgets.is_empty() {
        vec!["No widgets yet: right-click the wallpaper and pick Edit widgets.".into()]
    } else {
        config
            .desktop_widgets
            .iter()
            .map(|(output, list)| format!("{output}: {} widget{}", list.len(), if list.len() == 1 { "" } else { "s" }))
            .collect()
    };
    for line in lines {
        let row = Rect { x, y, w, h: cfg::ROW_HEIGHT };
        pane.left(&line, &TEXT_STYLE, x, row, p.text_dim);
        y += cfg::ROW_HEIGHT;
    }
}

fn tab_content(pane: &mut Pane, tab: Tab, x: f32, y: f32, w: f32, bottom: f32) {
    match tab {
        Tab::Ambient => ambient_tab(pane, x, y, w),
        Tab::Bar => bar_tab(pane, x, y, w),
        Tab::Displays => displays_tab(pane, x, y, w),
        Tab::General => general_tab(pane, x, y, w),
        Tab::Lock => lock_tab(pane, x, y, w, bottom),
        Tab::Wallpaper => wallpaper_tab(pane, x, y, w, bottom),
        Tab::Palette => palette_tab(pane, x, y, w),
        Tab::Launcher => {}
        Tab::Widgets => widgets_tab(pane, x, y, w),
    }
    pane.finish();
}

/// `on` or `off` when every connected monitor agrees, else "Mixed"; with no monitor, the global answer.
fn mixed(model: &Model, flag: impl Fn(&str) -> bool, on: &str, off: &str) -> String {
    let mut values: Vec<bool> = model.monitors().iter().map(|m| flag(m)).collect();
    if values.is_empty() {
        values.push(flag(""));
    }
    if values.iter().any(|&v| v != values[0]) { "Mixed".into() } else { (if values[0] { on } else { off }).into() }
}

/// The one-line state a menu tile shows under its name.
fn tab_summary(model: &Model, config: &Config, tab: Tab) -> String {
    match tab {
        Tab::Ambient => {
            let rain = if config.rain.mode == RainMode::Matrix { "Matrix" } else { "Stiletto" };
            let shape = if config.visualizer.visualizer_shape == VisualizerShape::Bar { "Bars" } else { "Sphere" };
            format!("{rain} / {shape}")
        }
        Tab::Bar if config.bar_disabled => "Disabled".into(),
        Tab::Bar => config.bar_style.label().into(),
        Tab::Displays => format!("{} connected", model.monitors().len()),
        Tab::General => (if config.animations_disabled { "Animations off" } else { "Animations on" }).into(),
        Tab::Lock => mixed(model, |m| wallpaper_lock_custom_for(config, m), "Custom", "Auto"),
        Tab::Wallpaper => mixed(model, |m| wallpaper_animated_for(config, m), "Animated", "Static"),
        Tab::Palette => {
            (if config.palette_source == PaletteSource::RegionCapture { "Region capture" } else { "Default" }).into()
        }
        Tab::Launcher => "Default".into(),
        Tab::Widgets => format!("{} saved", config.widget_profiles.len()),
    }
}

fn profile_strip(canvas: &mut dyn Canvas, art: &Art, x: f32, y: f32) {
    let p = palette();
    let size = cfg::AVATAR_SIZE;
    let avatar = Rect { x, y, w: size, h: size };
    let face = if art.face.is_empty() { NO_IMAGE } else { canvas.image(&art.face, size as i32 * 2) };
    let ring = |fill| {
        (
            fill,
            StickerStyle {
                outline: p.border_outer,
                border_width: cfg::AVATAR_BORDER,
                shadow: 0.0,
                ..StickerStyle::default()
            },
        )
    };
    if face != NO_IMAGE {
        canvas.rounded(avatar, size / 2.0, p.surface, 0.0, TRANSPARENT);
        canvas.begin_group(avatar, GroupOptions { clip: true, radius: size / 2.0, ..GroupOptions::default() });
        canvas.draw_image(face, Rect { x: 0.0, y: 0.0, w: avatar.w, h: avatar.h }, WHITE);
        canvas.end_group();
        let (fill, style) = ring(TRANSPARENT);
        sticker(canvas, avatar, size / 2.0, fill, &style);
    } else {
        let (fill, style) = ring(p.text_alpha04);
        sticker(canvas, avatar, size / 2.0, fill, &style);
        let glyph = canvas.measure(icons::USER, &ICON_STYLE);
        canvas.text(
            icons::USER,
            &ICON_STYLE,
            avatar.x + (avatar.w - glyph.w) / 2.0,
            avatar.y + (avatar.h - glyph.h) / 2.0,
            p.text,
        );
    }
    let text_x = x + size + cfg::PROFILE_LABEL_GAP;
    let name = canvas.measure(&art.user_name, &TEXT_STYLE);
    canvas.text(&art.user_name, &TEXT_STYLE, text_x, y, p.text);
    canvas.text(&art.uptime, &SMALL_STYLE, text_x, y + name.h + cfg::PROFILE_LINE_GAP, p.text_dim);
}

fn menu_page(pane: &mut Pane, art: &Art, x: f32, mut y: f32, w: f32) {
    let p = palette();
    profile_strip(pane.canvas, art, x, y);
    y += cfg::AVATAR_SIZE + cfg::MENU_TILE_GAP;
    let columns =
        if w > cfg::MENU_COLLAPSE_BREAKPOINT { cfg::MENU_COLUMNS_WIDE } else { cfg::MENU_COLUMNS_NARROW } as usize;
    let stagger = cfg::MENU_STAGGER;
    let tile_w = (w - stagger - cfg::MENU_TILE_GAP * (columns - 1) as f32) / columns as f32;
    let tints = [p.pop_a, p.pop_b, p.pop_c];
    let tabs = pane.model.tabs().to_vec();
    for (index, info) in tabs.iter().enumerate() {
        let (row, col) = (index / columns, index % columns);
        let r = Rect {
            x: x + if row % 2 == 1 { stagger } else { 0.0 } + col as f32 * (tile_w + cfg::MENU_TILE_GAP),
            y: y + row as f32 * (cfg::MENU_TILE_HEIGHT + cfg::MENU_TILE_GAP),
            w: tile_w,
            h: cfg::MENU_TILE_HEIGHT,
        };
        pane.chip(r, tints[index % 3]);
        let (ix, iy) = (r.x + cfg::MENU_TILE_PAD, r.y + cfg::MENU_TILE_PAD);
        pane.text(info.icon, &BIG_ICON_STYLE, ix, iy, p.text);
        let label_y = r.y + r.h - cfg::MENU_TILE_PAD - cfg::MENU_LABEL_BLOCK;
        let label = pane.text(info.label, &TITLE_STYLE, ix, label_y, p.text);
        let summary = tab_summary(pane.model, pane.config, info.tab);
        pane.text(&summary, &SMALL_STYLE, ix, label_y + label.h, with_alpha(p.text, cfg::LABEL_OPACITY));
        pane.region(r, Act::Tab, info.tab as i32, 0);
    }
}

pub fn paint(canvas: &mut dyn Canvas, model: &mut Model, art: &Art, width: f32, height: f32) -> Frame {
    let p = palette();
    model.begin_frame();
    let pw = (width - 2.0 * cfg::CARD_MARGIN).min(cfg::CARD_MAX_WIDTH);
    let ph = (height - 2.0 * cfg::CARD_MARGIN).min(cfg::CARD_MAX_HEIGHT);
    let px = (width - pw) / 2.0;
    let py = (height - ph) / 2.0;
    let mut frame = Frame { panel: Rect { x: px, y: py, w: pw, h: ph }, ..Frame::default() };
    model.set_panel(frame.panel);

    let style = ScrollMetrics::default();
    let sequence = model.sequence();
    let slide = scroll_slide_offset(
        ScrollEntry::FromBottom,
        sequence.slide(),
        scroll_bounds(&scroll_geometry(frame.panel, 0.0, &style)),
        width,
        height,
    );
    paint_scroll(
        canvas,
        &scroll_geometry(Rect { x: px, y: py + slide.dy, w: pw, h: ph }, sequence.scroll(), &style),
        &style,
    );
    let grid = sequence.grid();
    if grid <= 0.0 {
        return frame;
    }
    canvas.set_opacity(grid);

    let pad = cfg::CARD_PADDING;
    let header_y = py + pad;
    let menu = model.in_menu();
    let mut title_x = px + pad;
    let mut title_text = "Settings";
    if !menu {
        let back = Rect {
            x: px + pad,
            y: header_y + (cfg::HEADER_HEIGHT - cfg::BACK_HEIGHT) / 2.0,
            w: cfg::BACK_WIDTH,
            h: cfg::BACK_HEIGHT,
        };
        selectable(canvas, back, metrics::RADIUS_WIDGET, false, false, p.accent_container, 1.0);
        let arrow = canvas.measure(icons::CHEVRON_LEFT, &ICON_STYLE);
        canvas.text(
            icons::CHEVRON_LEFT,
            &ICON_STYLE,
            back.x + cfg::TILE_MARGIN / 2.0,
            back.y + (back.h - arrow.h) / 2.0,
            p.text,
        );
        let back_label = canvas.measure("Menu", &TEXT_STYLE);
        canvas.text(
            "Menu",
            &TEXT_STYLE,
            back.x + cfg::TILE_MARGIN + arrow.w,
            back.y + (back.h - back_label.h) / 2.0,
            p.text,
        );
        model.add_region(back, Act::Menu, 0, 0);
        title_x = back.x + back.w + cfg::TILE_MARGIN;
        if let Some(info) = model.tabs().iter().find(|t| t.tab == model.active_tab()) {
            title_text = info.label;
        }
    }
    let title = canvas.measure(title_text, &TITLE_STYLE);
    canvas.text(title_text, &TITLE_STYLE, title_x, header_y + (cfg::HEADER_HEIGHT - title.h) / 2.0, p.text);
    let close = Rect {
        x: px + pw - pad - cfg::ACTION_BUTTON_SIZE,
        y: header_y + (cfg::HEADER_HEIGHT - cfg::ACTION_BUTTON_SIZE) / 2.0,
        w: cfg::ACTION_BUTTON_SIZE,
        h: cfg::ACTION_BUTTON_SIZE,
    };
    selectable(canvas, close, metrics::RADIUS_WIDGET, false, false, p.accent_container, 1.0);
    let close_size = canvas.measure(icons::CLOSE, &ICON_STYLE);
    canvas.text(
        icons::CLOSE,
        &ICON_STYLE,
        close.x + (close.w - close_size.w) / 2.0,
        close.y + (close.h - close_size.h) / 2.0,
        p.text,
    );
    model.add_region(close, Act::Close, 0, 0);

    let mut content_y = header_y + cfg::HEADER_HEIGHT + cfg::HEADER_DIVIDER_GAP;
    canvas.rect(Rect { x: px + pad, y: content_y, w: pw - 2.0 * pad, h: 1.0 }, p.text_alpha11);
    content_y += 1.0 + cfg::CONTENT_GAP;

    let content_x = px + pad;
    let content_w = pw - 2.0 * pad;
    let bottom = py + ph - pad;
    let config = model.config().clone();
    let alpha = model.tab_alpha();
    let active = model.active_tab();
    let mut pane = Pane::new(canvas, model, &config, alpha);
    if menu {
        menu_page(&mut pane, art, content_x, content_y, content_w);
    } else {
        tab_content(&mut pane, active, content_x, content_y, content_w, bottom);
    }
    frame.input = pane.input;
    frame.caret = pane.input.map(|(_, f)| f.caret).unwrap_or_default();
    canvas.set_opacity(1.0);
    frame
}
