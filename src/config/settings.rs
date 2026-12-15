use std::collections::BTreeMap;

use serde_json::{Map, Value};

use crate::base::paths::home;
use crate::config::file::{collapse_home, expand_home, user_config_path};
use crate::config::visualizer_config;

/// Every bar slot's config name, in the default left, centre and right order.
pub const BAR_SLOTS: [&str; 12] = [
    "logout",
    "workspaceInfo",
    "media",
    "tray",
    "status",
    "workspaces",
    "time",
    "date",
    "dock",
    "resource",
    "brightness",
    "battery",
];

/// The bar's left, centre and right slot names; a slot in none is off the bar.
pub type BarZones = [Vec<String>; 3];

pub fn default_bar_zones() -> BarZones {
    let names = |r: std::ops::Range<usize>| BAR_SLOTS[r].iter().map(|s| s.to_string()).collect();
    [names(0..4), names(4..8), names(8..12)]
}

const INSTALLED_WALLPAPER: &str = "/usr/share/astralia-shell/wallpaper/default.jpg";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BarStyle {
    #[default]
    Continuous,
    Okinami,
    Pop,
}

impl BarStyle {
    pub const ALL: [BarStyle; 3] = [BarStyle::Continuous, BarStyle::Okinami, BarStyle::Pop];

    pub fn name(self) -> &'static str {
        match self {
            BarStyle::Continuous => "continuous",
            BarStyle::Okinami => "okinami",
            BarStyle::Pop => "pop",
        }
    }
    /// The name the settings show.
    pub fn label(self) -> &'static str {
        match self {
            BarStyle::Continuous => "Continuous",
            BarStyle::Okinami => "Okinami",
            BarStyle::Pop => "Pop!",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PaletteSource {
    #[default]
    DefaultPalette,
    RegionCapture,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MonitorOverride {
    pub enabled: bool,
    pub osd: bool,
    pub notifications: bool,
    pub autohide: bool,
    /// Whether `autohide`, `bar_disabled` and `expand_widgets` apply; separate from `enabled`.
    pub bar_override: bool,
    pub bar_disabled: bool,
    pub expand_widgets: bool,
    pub lock: bool,
}

impl Default for MonitorOverride {
    fn default() -> Self {
        MonitorOverride {
            enabled: false,
            osd: true,
            notifications: true,
            autohide: false,
            bar_override: false,
            bar_disabled: false,
            expand_widgets: false,
            lock: true,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VisualizerShape {
    #[default]
    Bar,
    Sphere,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VisualizerParams {
    pub visualizer_shape: VisualizerShape,
    pub fps: i32,
    pub particle_thin: f32,
    pub particle_size: i32,
    pub fractal_complexity: i32,
    pub glow_directions: f32,
    pub glow_quality: f32,
}

impl Default for VisualizerParams {
    fn default() -> Self {
        VisualizerParams {
            visualizer_shape: VisualizerShape::Bar,
            fps: visualizer_config::FPS,
            particle_thin: 0.12,
            particle_size: visualizer_config::PARTICLE_SIZE,
            fractal_complexity: 3,
            glow_directions: 16.0,
            glow_quality: 6.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RainMode {
    #[default]
    Matrix,
    Stiletto,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RainParams {
    pub mode: RainMode,
    pub async_speed: bool,
}

type Columns = BTreeMap<String, Vec<String>>;
type Counts = BTreeMap<String, i32>;

/// A saved wallpaper slot: its folder, columns, column counts and fill modes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WallpaperProfile {
    pub dir: String,
    pub columns: Columns,
    pub column_counts: Counts,
    pub fill_modes: Columns,
}

pub type Profiles = BTreeMap<String, WallpaperProfile>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WidgetKind {
    Clock,
    Calendar,
    Media,
    Sysmon,
    Sticker,
}

impl WidgetKind {
    pub const ALL: [WidgetKind; 5] =
        [WidgetKind::Clock, WidgetKind::Calendar, WidgetKind::Media, WidgetKind::Sysmon, WidgetKind::Sticker];

    pub fn name(self) -> &'static str {
        match self {
            WidgetKind::Clock => "clock",
            WidgetKind::Calendar => "calendar",
            WidgetKind::Media => "media",
            WidgetKind::Sysmon => "sysmon",
            WidgetKind::Sticker => "sticker",
        }
    }
}

/// One desktop widget: its top-left in logical px on its output. `w`, `h` and `path` are the
/// sticker's; the other kinds size themselves.
#[derive(Clone, Debug, PartialEq)]
pub struct WidgetSpec {
    pub kind: WidgetKind,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub path: String,
    /// Size factor, `SCALE_MIN`..=`SCALE_MAX`.
    pub scale: f32,
    /// Clockwise quarter turns in degrees: 0, 90, 180 or 270.
    pub rotation: i32,
}

/// Every output's widget list, by output name.
pub type WidgetLayout = BTreeMap<String, Vec<WidgetSpec>>;

/// The key in `widgets.json` that holds the profiles rather than an output's list.
const PROFILES_KEY: &str = "profiles";

/// Saves every output's current widgets as `name`, replacing a profile of that name; a blank
/// name is ignored.
pub fn widget_profile_save(cfg: &mut Config, name: &str) {
    let name = name.trim();
    if !name.is_empty() {
        cfg.widget_profiles.insert(name.into(), cfg.desktop_widgets.clone());
    }
}

/// Puts back the lists of the outputs profile `name` holds; other outputs keep theirs. False when
/// there is no such profile.
pub fn widget_profile_load(cfg: &mut Config, name: &str) -> bool {
    let Some(layout) = cfg.widget_profiles.get(name).cloned() else {
        return false;
    };
    cfg.desktop_widgets.extend(layout);
    true
}

pub fn widget_profile_delete(cfg: &mut Config, name: &str) {
    cfg.widget_profiles.remove(name);
}

pub const STICKER_SIZE: f32 = 200.0;
pub const SCALE_MIN: f32 = 0.5;
pub const SCALE_MAX: f32 = 3.0;

/// Any angle as the nearest quarter turn in 0..360.
pub fn quarter_turn(deg: f64) -> i32 {
    ((deg / 90.0).round() as i64).rem_euclid(4) as i32 * 90
}

impl WidgetSpec {
    /// A widget of `kind` at `(x, y)` with every other field at its default.
    pub fn at(kind: WidgetKind, x: f32, y: f32) -> WidgetSpec {
        WidgetSpec { kind, x, y, w: STICKER_SIZE, h: STICKER_SIZE, path: String::new(), scale: 1.0, rotation: 0 }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub wallpaper_path: String,
    pub wallpaper_dir: String,
    pub wallpaper_columns: Columns,
    pub wallpaper_column_counts: Counts,
    pub wallpaper_fill_modes: Columns,

    pub wallpaper_animated_enabled: bool,
    /// Per output; an output not listed follows `wallpaper_animated_enabled`.
    pub wallpaper_animated_outputs: BTreeMap<String, bool>,
    pub wallpaper_animated_dir: String,
    pub wallpaper_animated_columns: Columns,
    pub wallpaper_animated_column_counts: Counts,
    pub wallpaper_animated_fill_modes: Columns,

    pub lock_wallpaper_custom: bool,
    /// Per output; an output not listed follows `lock_wallpaper_custom`.
    pub lock_wallpaper_custom_outputs: BTreeMap<String, bool>,
    pub lock_wallpaper_dir: String,
    pub lock_wallpaper_columns: Columns,
    pub lock_wallpaper_column_counts: Counts,
    pub lock_wallpaper_fill_modes: Columns,

    pub wallpaper_profiles: Profiles,
    pub lock_wallpaper_profiles: Profiles,
    pub wallpaper_animated_profiles: Profiles,

    pub palette_source: PaletteSource,
    pub capture_monitor: String,
    pub capture_column: i32,

    pub autohide: bool,
    pub bar_disabled: bool,
    pub expand_widgets: bool,
    pub bar_style: BarStyle,
    pub bar_zones: BarZones,
    pub default_osd: bool,
    pub default_notifications: bool,
    pub default_wallpaper: bool,
    pub default_lock: bool,
    pub monitor_overrides: BTreeMap<String, MonitorOverride>,
    /// Desktop widgets per output name; an output not listed has none.
    pub desktop_widgets: WidgetLayout,
    /// Named layouts the user can reset to, each holding every output's list it was saved with.
    pub widget_profiles: BTreeMap<String, WidgetLayout>,

    pub animations_disabled: bool,

    pub logout_logo_path: String,
    pub sync_compositor_borders: bool,

    pub visualizer: VisualizerParams,
    pub rain: RainParams,
}

impl Config {
    /// The defaults with directories under `home`.
    pub fn with_home(home: &str) -> Config {
        Config {
            wallpaper_path: default_wallpaper_path(),
            wallpaper_dir: format!("{home}/Pictures"),
            wallpaper_columns: Columns::new(),
            wallpaper_column_counts: Counts::new(),
            wallpaper_fill_modes: Columns::new(),
            wallpaper_animated_enabled: false,
            wallpaper_animated_outputs: BTreeMap::new(),
            wallpaper_animated_dir: format!("{home}/Videos"),
            wallpaper_animated_columns: Columns::new(),
            wallpaper_animated_column_counts: Counts::new(),
            wallpaper_animated_fill_modes: Columns::new(),
            lock_wallpaper_custom: false,
            lock_wallpaper_custom_outputs: BTreeMap::new(),
            lock_wallpaper_dir: format!("{home}/Pictures"),
            lock_wallpaper_columns: Columns::new(),
            lock_wallpaper_column_counts: Counts::new(),
            lock_wallpaper_fill_modes: Columns::new(),
            wallpaper_profiles: Profiles::new(),
            lock_wallpaper_profiles: Profiles::new(),
            wallpaper_animated_profiles: Profiles::new(),
            palette_source: PaletteSource::DefaultPalette,
            capture_monitor: String::new(),
            capture_column: 0,
            autohide: false,
            bar_disabled: false,
            expand_widgets: false,
            bar_style: BarStyle::Continuous,
            bar_zones: default_bar_zones(),
            default_osd: true,
            default_notifications: true,
            default_wallpaper: true,
            default_lock: true,
            monitor_overrides: BTreeMap::new(),
            desktop_widgets: BTreeMap::new(),
            widget_profiles: BTreeMap::new(),
            animations_disabled: false,
            logout_logo_path: String::new(),
            sync_compositor_borders: true,
            visualizer: VisualizerParams::default(),
            rain: RainParams::default(),
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Config::with_home(&home())
    }
}

pub fn default_wallpaper_path() -> String {
    if std::path::Path::new(INSTALLED_WALLPAPER).exists() {
        return INSTALLED_WALLPAPER.to_string();
    }
    concat!(env!("CARGO_MANIFEST_DIR"), "/assets/wallpaper/default.jpg").to_string()
}

/// The directory the shell's config files live in.
pub fn config_dir() -> String {
    user_config_path("astralia")
}

/// The single file the config lived in before the split; migrated once by the settings service.
pub const LEGACY_FILE: &str = "config.json";

/// The config as its three files' texts; `None` is a missing file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ConfigFiles {
    /// `settings.json`: bar, displays, general, palette, ambient.
    pub settings: Option<String>,
    /// `wallpapers.json`: the wallpaper section's object.
    pub wallpapers: Option<String>,
    /// `widgets.json`: output name to widget list.
    pub widgets: Option<String>,
}

impl ConfigFiles {
    pub const NAMES: [&str; 3] = ["settings.json", "wallpapers.json", "widgets.json"];

    fn slots(&self) -> [&Option<String>; 3] {
        [&self.settings, &self.wallpapers, &self.widgets]
    }

    pub fn read(dir: &str) -> ConfigFiles {
        let read = |name: &str| crate::config::file::read_text_file(&format!("{dir}/{name}"));
        let [settings, wallpapers, widgets] = ConfigFiles::NAMES.map(read);
        ConfigFiles { settings, wallpapers, widgets }
    }

    pub fn any(&self) -> bool {
        self.slots().iter().any(|t| t.is_some())
    }

    /// Writes every text that differs from `on_disk`; false when a write failed.
    pub fn write_changed(&self, dir: &str, on_disk: &ConfigFiles) -> bool {
        let mut ok = true;
        for ((name, text), old) in ConfigFiles::NAMES.iter().zip(self.slots()).zip(on_disk.slots()) {
            if let Some(text) = text.as_ref().filter(|t| Some(*t) != old.as_ref()) {
                ok &= crate::config::file::write_text_file(&format!("{dir}/{name}"), text);
            }
        }
        ok
    }
}

/// A file's top-level object; a missing file is `None`, a broken one is logged and `None`.
fn file_object(text: Option<&String>, name: &str) -> Option<Object> {
    match serde_json::from_str::<Value>(text?) {
        Ok(Value::Object(object)) => Some(object),
        _ => {
            ::log::warn!("settings: {name} is not a JSON object, ignored");
            None
        }
    }
}

pub fn parse_files(files: &ConfigFiles) -> Config {
    parse_files_in(files, &home())
}

/// The three files merged into the one-file layout (`wallpaper`, `desktop.widgets`) and parsed.
pub fn parse_files_in(files: &ConfigFiles, home: &str) -> Config {
    let [settings, wallpapers, widgets] = ConfigFiles::NAMES;
    let mut root = file_object(files.settings.as_ref(), settings).unwrap_or_default();
    if let Some(wallpaper) = file_object(files.wallpapers.as_ref(), wallpapers) {
        root.insert("wallpaper".into(), Value::Object(wallpaper));
    }
    if let Some(widgets) = file_object(files.widgets.as_ref(), widgets) {
        root.insert("desktop".into(), serde_json::json!({ "widgets": widgets }));
    }
    parse_root(&root, home)
}

fn active_override<'a>(cfg: &'a Config, monitor: &str) -> Option<&'a MonitorOverride> {
    cfg.monitor_overrides.get(monitor).filter(|o| o.enabled)
}

pub fn osd_enabled_for(cfg: &Config, monitor: &str) -> bool {
    active_override(cfg, monitor).map_or(cfg.default_osd, |o| o.osd)
}

pub fn notifications_enabled_for(cfg: &Config, monitor: &str) -> bool {
    active_override(cfg, monitor).map_or(cfg.default_notifications, |o| o.notifications)
}

fn bar_override<'a>(cfg: &'a Config, monitor: &str) -> Option<&'a MonitorOverride> {
    cfg.monitor_overrides.get(monitor).filter(|o| o.bar_override)
}

pub fn autohide_enabled_for(cfg: &Config, monitor: &str) -> bool {
    bar_override(cfg, monitor).map_or(cfg.autohide, |o| o.autohide)
}

pub fn bar_disabled_for(cfg: &Config, monitor: &str) -> bool {
    bar_override(cfg, monitor).map_or(cfg.bar_disabled, |o| o.bar_disabled)
}

pub fn expand_widgets_for(cfg: &Config, monitor: &str) -> bool {
    bar_override(cfg, monitor).map_or(cfg.expand_widgets, |o| o.expand_widgets)
}

pub fn lock_enabled_for(cfg: &Config, monitor: &str) -> bool {
    active_override(cfg, monitor).map_or(cfg.default_lock, |o| o.lock)
}

type Object = Map<String, Value>;

fn section<'a>(root: &'a Object, key: &str, legacy_key: &str) -> Option<&'a Object> {
    root.get(key).and_then(Value::as_object).or_else(|| root.get(legacy_key).and_then(Value::as_object))
}

fn object_in<'a>(parent: Option<&'a Object>, key: &str) -> Option<&'a Object> {
    parent?.get(key)?.as_object()
}

/// A present key decides even when wrongly typed (then the fallback); the legacy key is read only
/// when the new one is absent.
fn flag_or_legacy(object: Option<&Object>, key: &str, legacy_key: &str, fallback: bool) -> bool {
    let Some(object) = object else {
        return fallback;
    };
    let found = object.get(key).or_else(|| object.get(legacy_key));
    found.and_then(Value::as_bool).unwrap_or(fallback)
}

fn flag(object: Option<&Object>, key: &str, fallback: bool) -> bool {
    flag_or_legacy(object, key, key, fallback)
}

fn number(object: Option<&Object>, key: &str) -> Option<f64> {
    object?.get(key)?.as_f64()
}

fn integer(object: Option<&Object>, key: &str, fallback: i32) -> i32 {
    number(object, key).map_or(fallback, |n| n as i32)
}

fn real(object: Option<&Object>, key: &str, fallback: f32) -> f32 {
    number(object, key).map_or(fallback, |n| n as f32)
}

fn text(object: Option<&Object>, key: &str, fallback: &str) -> String {
    object.and_then(|o| o.get(key)).and_then(Value::as_str).unwrap_or(fallback).to_string()
}

/// `~` expansion that leaves the path alone when `HOME` is unset.
fn expand(path: String, home: &str) -> String {
    if home.is_empty() { path } else { expand_home(&path, home) }
}

fn read_columns(wallpaper: Option<&Object>, key: &str, out: &mut Columns, home: Option<&str>) {
    let Some(map) = object_in(wallpaper, key) else {
        return;
    };
    for (name, value) in map {
        let Some(items) = value.as_array() else {
            continue;
        };
        let values = items.iter().filter_map(Value::as_str).map(|s| match home {
            Some(home) => expand(s.to_string(), home),
            None => s.to_string(),
        });
        out.insert(name.clone(), values.collect());
    }
}

fn read_counts(wallpaper: Option<&Object>, key: &str, out: &mut Counts) {
    let Some(map) = object_in(wallpaper, key) else {
        return;
    };
    for (name, value) in map {
        if let Some(n) = value.as_f64() {
            out.insert(name.clone(), n as i32);
        }
    }
}

fn read_flags(wallpaper: Option<&Object>, key: &str, out: &mut BTreeMap<String, bool>) {
    for (name, value) in object_in(wallpaper, key).into_iter().flatten() {
        if let Some(on) = value.as_bool() {
            out.insert(name.clone(), on);
        }
    }
}

fn read_profiles(wallpaper: Option<&Object>, key: &str, out: &mut Profiles, home: &str) {
    let Some(map) = object_in(wallpaper, key) else {
        return;
    };
    for (name, value) in map {
        let Some(value) = value.as_object() else {
            continue;
        };
        let value = Some(value);
        let mut p = WallpaperProfile { dir: expand(text(value, "dir", ""), home), ..WallpaperProfile::default() };
        read_columns(value, "columns", &mut p.columns, Some(home));
        read_counts(value, "columnCounts", &mut p.column_counts);
        read_columns(value, "fillModes", &mut p.fill_modes, None);
        out.insert(name.clone(), p);
    }
}

const RESERVED_DISPLAYS_KEYS: [&str; 10] = [
    "defaultBar",
    "defaultOsd",
    "defaultNotifications",
    "defaultWallpaper",
    "defaultLock",
    "defaultSpark",
    "defaultHeralds",
    "defaultExpanse",
    "defaultPenance",
    "idle",
];

/// Output name to widget list, as `widgets.json` and each of its profiles hold them; the
/// `profiles` key is not an output.
fn read_layout(object: Option<&Object>, home: &str) -> WidgetLayout {
    let mut layout = WidgetLayout::new();
    for (name, list) in object.into_iter().flatten() {
        let Some(list) = list.as_array().filter(|_| name != PROFILES_KEY) else {
            continue;
        };
        let specs = list.iter().filter_map(Value::as_object).filter_map(|w| {
            let w = Some(w);
            let kind = text(w, "kind", "");
            let Some(kind) = WidgetKind::ALL.into_iter().find(|k| k.name() == kind) else {
                ::log::warn!("config: unknown desktop widget '{kind}' on {name}");
                return None;
            };
            Some(WidgetSpec {
                w: real(w, "w", STICKER_SIZE).max(1.0),
                h: real(w, "h", STICKER_SIZE).max(1.0),
                path: expand(text(w, "path", ""), home),
                scale: real(w, "scale", 1.0).clamp(SCALE_MIN, SCALE_MAX),
                rotation: quarter_turn(number(w, "rotation").unwrap_or(0.0)),
                ..WidgetSpec::at(kind, real(w, "x", 0.0), real(w, "y", 0.0))
            })
        });
        layout.insert(name.clone(), specs.collect());
    }
    layout
}

/// Known names only, each in the first zone that lists it.
fn read_bar_zones(layout: &Object) -> BarZones {
    let mut seen: Vec<String> = Vec::new();
    BAR_ZONE_KEYS.map(|key| {
        let mut zone = Vec::new();
        for name in layout.get(key).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
            if BAR_SLOTS.contains(&name) && !seen.iter().any(|s| s == name) {
                seen.push(name.to_string());
                zone.push(name.to_string());
            }
        }
        zone
    })
}

const BAR_ZONE_KEYS: [&str; 3] = ["left", "center", "right"];

pub fn parse_config(text: &str) -> Config {
    parse_config_in(text, &home())
}

/// `parse_config` with `~` and the default directories resolved against `home`.
pub fn parse_config_in(source: &str, home: &str) -> Config {
    match serde_json::from_str::<Value>(source) {
        Ok(Value::Object(root)) => parse_root(&root, home),
        _ => Config::with_home(home),
    }
}

fn parse_root(root: &Object, home: &str) -> Config {
    let mut cfg = Config::with_home(home);

    let bar = section(root, "bar", "qixing");
    cfg.autohide = flag(bar, "autohideEnabled", cfg.autohide);
    cfg.bar_disabled = flag(bar, "disabled", cfg.bar_disabled);
    cfg.expand_widgets = flag(bar, "expandWidgets", cfg.expand_widgets);
    let style = text(bar, "style", BarStyle::Continuous.name());
    if let Some(style) = BarStyle::ALL.into_iter().find(|s| s.name() == style) {
        cfg.bar_style = style;
    }
    if let Some(layout) = object_in(bar, "layout") {
        cfg.bar_zones = read_bar_zones(layout);
    }

    let wallpaper = section(root, "wallpaper", "expanse");
    cfg.wallpaper_path = expand(text(wallpaper, "path", &cfg.wallpaper_path), home);
    cfg.wallpaper_dir = expand(text(wallpaper, "dir", &cfg.wallpaper_dir), home);
    read_columns(wallpaper, "columns", &mut cfg.wallpaper_columns, Some(home));
    read_counts(wallpaper, "columnCounts", &mut cfg.wallpaper_column_counts);
    read_columns(wallpaper, "fillModes", &mut cfg.wallpaper_fill_modes, None);
    cfg.wallpaper_animated_enabled = flag(wallpaper, "animatedEnabled", cfg.wallpaper_animated_enabled);
    read_flags(wallpaper, "animatedOutputs", &mut cfg.wallpaper_animated_outputs);
    cfg.wallpaper_animated_dir = expand(text(wallpaper, "animatedDir", &cfg.wallpaper_animated_dir), home);
    read_columns(wallpaper, "animatedColumns", &mut cfg.wallpaper_animated_columns, Some(home));
    read_counts(wallpaper, "animatedColumnCounts", &mut cfg.wallpaper_animated_column_counts);
    read_columns(wallpaper, "animatedFillModes", &mut cfg.wallpaper_animated_fill_modes, None);
    cfg.lock_wallpaper_custom = flag(wallpaper, "lockCustom", cfg.lock_wallpaper_custom);
    read_flags(wallpaper, "lockCustomOutputs", &mut cfg.lock_wallpaper_custom_outputs);
    cfg.lock_wallpaper_dir = expand(text(wallpaper, "lockDir", &cfg.lock_wallpaper_dir), home);
    read_columns(wallpaper, "lockColumns", &mut cfg.lock_wallpaper_columns, Some(home));
    read_counts(wallpaper, "lockColumnCounts", &mut cfg.lock_wallpaper_column_counts);
    read_columns(wallpaper, "lockFillModes", &mut cfg.lock_wallpaper_fill_modes, None);
    read_profiles(wallpaper, "profiles", &mut cfg.wallpaper_profiles, home);
    read_profiles(wallpaper, "lockProfiles", &mut cfg.lock_wallpaper_profiles, home);
    read_profiles(wallpaper, "animatedProfiles", &mut cfg.wallpaper_animated_profiles, home);
    cfg.palette_source = if text(object_in(Some(root), "palette"), "source", "") == "region" {
        PaletteSource::RegionCapture
    } else {
        PaletteSource::DefaultPalette
    };
    cfg.capture_monitor = text(wallpaper, "captureMonitor", &cfg.capture_monitor);
    cfg.capture_column = integer(wallpaper, "captureColumn", cfg.capture_column);

    let displays = object_in(Some(root), "displays");
    cfg.default_osd = flag_or_legacy(displays, "defaultOsd", "defaultSpark", cfg.default_osd);
    cfg.default_notifications =
        flag_or_legacy(displays, "defaultNotifications", "defaultHeralds", cfg.default_notifications);
    cfg.default_wallpaper = flag_or_legacy(displays, "defaultWallpaper", "defaultExpanse", cfg.default_wallpaper);
    cfg.default_lock = flag_or_legacy(displays, "defaultLock", "defaultPenance", cfg.default_lock);
    for (name, value) in displays.into_iter().flatten() {
        let Some(value) = value.as_object().filter(|_| !RESERVED_DISPLAYS_KEYS.contains(&name.as_str())) else {
            continue;
        };
        let value = Some(value);
        let d = MonitorOverride::default();
        let enabled = flag(value, "_enabled", d.enabled);
        let mo = MonitorOverride {
            enabled,
            osd: flag_or_legacy(value, "osd", "spark", d.osd),
            notifications: flag_or_legacy(value, "notifications", "heralds", d.notifications),
            autohide: flag(value, "autohide", d.autohide),
            // Written before the bar had its own switch, the display override covered autohide.
            bar_override: flag(value, "barOverride", enabled),
            bar_disabled: flag(value, "barDisabled", d.bar_disabled),
            expand_widgets: flag(value, "expandWidgets", cfg.expand_widgets),
            lock: flag_or_legacy(value, "lock", "penance", d.lock),
        };
        cfg.monitor_overrides.insert(name.clone(), mo);
    }

    let widgets = object_in(object_in(Some(root), "desktop"), "widgets");
    cfg.desktop_widgets = read_layout(widgets, home);
    for (name, layout) in object_in(widgets, PROFILES_KEY).into_iter().flatten() {
        cfg.widget_profiles.insert(name.clone(), read_layout(layout.as_object(), home));
    }

    let general = object_in(Some(root), "general");
    let legacy_disabled = flag(section(root, "animation", "animation"), "disabled", cfg.animations_disabled);
    cfg.animations_disabled = flag(general, "animationsDisabled", legacy_disabled);

    cfg.logout_logo_path = expand(text(general, "logoutLogoPath", &cfg.logout_logo_path), home);
    cfg.sync_compositor_borders = flag(general, "syncCompositorBorders", cfg.sync_compositor_borders);

    use visualizer_config as vc;
    let ambient = object_in(Some(root), "ambient");
    let visualizer = object_in(ambient, "visualizer").or_else(|| section(root, "visualizer", "resonance"));
    let v = &mut cfg.visualizer;
    v.fps = integer(visualizer, "fps", v.fps).clamp(vc::FPS_MIN, vc::FPS_MAX);
    v.particle_thin =
        real(visualizer, "particleThin", v.particle_thin).clamp(vc::PARTICLE_THIN_MIN, vc::PARTICLE_THIN_MAX);
    v.particle_size = vc::PARTICLE_SIZE;
    v.fractal_complexity =
        integer(visualizer, "fractalComplexity", v.fractal_complexity).clamp(vc::COMPLEXITY_MIN, vc::COMPLEXITY_MAX);
    v.glow_directions =
        real(visualizer, "glowDirections", v.glow_directions).clamp(vc::GLOW_DIRECTIONS_MIN, vc::GLOW_DIRECTIONS_MAX);
    v.glow_quality = real(visualizer, "glowQuality", v.glow_quality).clamp(vc::GLOW_QUALITY_MIN, vc::GLOW_QUALITY_MAX);
    v.visualizer_shape = if text(visualizer, "visualizerShape", "bar") == "sphere" {
        VisualizerShape::Sphere
    } else {
        VisualizerShape::Bar
    };

    let rain = object_in(ambient, "rain").or_else(|| object_in(Some(root), "rain"));
    cfg.rain.mode = if text(rain, "mode", "matrix") == "stiletto" { RainMode::Stiletto } else { RainMode::Matrix };
    cfg.rain.async_speed = flag(rain, "asyncSpeed", false);
    cfg
}

/// An ordered JSON value: the writer keeps insertion order, which `serde_json::Map` does not.
enum Json {
    Bool(bool),
    Number(f64),
    Str(String),
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

fn object(items: Vec<(&str, Json)>) -> Json {
    Json::Object(items.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

fn write_string(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

/// Shortest round-trip digits, as `std::to_chars`, for the magnitudes a config holds.
fn write_number(out: &mut String, value: f64) {
    if value.is_finite() { out.push_str(&value.to_string()) } else { out.push_str("null") }
}

fn write_value(out: &mut String, value: &Json, depth: usize) {
    let newline = |out: &mut String, level: usize| {
        out.push('\n');
        out.push_str(&"  ".repeat(level));
    };
    match value {
        Json::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Json::Number(n) => write_number(out, *n),
        Json::Str(s) => write_string(out, s),
        Json::Array(items) if items.is_empty() => out.push_str("[]"),
        Json::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                newline(out, depth + 1);
                write_value(out, item, depth + 1);
            }
            newline(out, depth);
            out.push(']');
        }
        Json::Object(items) if items.is_empty() => out.push_str("{}"),
        Json::Object(items) => {
            out.push('{');
            for (i, (key, item)) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                newline(out, depth + 1);
                write_string(out, key);
                out.push_str(": ");
                write_value(out, item, depth + 1);
            }
            newline(out, depth);
            out.push('}');
        }
    }
}

/// The config in the old one-file layout (`config.json`), paths under `home` written as `~`; kept for tests.
#[cfg(test)]
pub fn serialize_config_in(cfg: &Config, home: &str) -> String {
    let mut items = root_items(cfg, home);
    let widgets = take(&mut items, "widgets");
    // Written only when present, so a config without widgets keeps its old shape.
    if !cfg.desktop_widgets.is_empty() || !cfg.widget_profiles.is_empty() {
        let at = items.iter().position(|(k, _)| *k == "displays").unwrap_or(items.len());
        items.insert(at, ("desktop", object(vec![("widgets", widgets)])));
    }
    text_of(&object(items))
}

pub fn serialize_files(cfg: &Config) -> ConfigFiles {
    serialize_files_in(cfg, &home())
}

/// The config as its three files: the wallpaper section and the widget lists go to their own.
pub fn serialize_files_in(cfg: &Config, home: &str) -> ConfigFiles {
    let mut items = root_items(cfg, home);
    let widgets = take(&mut items, "widgets");
    let wallpaper = take(&mut items, "wallpaper");
    ConfigFiles {
        settings: Some(text_of(&object(items))),
        wallpapers: Some(text_of(&wallpaper)),
        widgets: Some(text_of(&widgets)),
    }
}

fn take(items: &mut Vec<(&'static str, Json)>, key: &str) -> Json {
    let i = items.iter().position(|(k, _)| *k == key).expect("every root key is built");
    items.remove(i).1
}

fn text_of(json: &Json) -> String {
    let mut out = String::new();
    write_value(&mut out, json, 0);
    out.push('\n');
    out
}

/// The top-level sections in file order, with the widget lists as a bare `widgets` entry.
fn root_items(cfg: &Config, home: &str) -> Vec<(&'static str, Json)> {
    use Json::{Bool, Number, Str};
    let path = |p: &str| Str(collapse_home(p, home));
    let columns = |c: &Columns, collapse: bool| {
        Json::Object(
            c.iter()
                .map(|(name, values)| {
                    let items = values.iter().map(|v| if collapse { path(v) } else { Str(v.clone()) });
                    (name.clone(), Json::Array(items.collect()))
                })
                .collect(),
        )
    };
    let counts = |c: &Counts| Json::Object(c.iter().map(|(name, n)| (name.clone(), Number(f64::from(*n)))).collect());
    // A float goes through its shortest decimal text, so 0.12f is written as 0.12.
    let float = |f: f32| Number(f.to_string().parse().unwrap_or(f64::from(f)));
    let int = |n: i32| Number(f64::from(n));

    let profiles = |p: &Profiles| {
        Json::Object(
            p.iter()
                .map(|(name, p)| {
                    let saved = object(vec![
                        ("dir", path(&p.dir)),
                        ("columns", columns(&p.columns, true)),
                        ("columnCounts", counts(&p.column_counts)),
                        ("fillModes", columns(&p.fill_modes, false)),
                    ]);
                    (name.clone(), saved)
                })
                .collect(),
        )
    };
    let mut wallpaper = vec![
        ("path", path(&cfg.wallpaper_path)),
        ("dir", path(&cfg.wallpaper_dir)),
        ("columns", columns(&cfg.wallpaper_columns, true)),
        ("columnCounts", counts(&cfg.wallpaper_column_counts)),
        ("fillModes", columns(&cfg.wallpaper_fill_modes, false)),
        ("animatedEnabled", Bool(cfg.wallpaper_animated_enabled)),
        ("animatedDir", path(&cfg.wallpaper_animated_dir)),
        ("animatedColumns", columns(&cfg.wallpaper_animated_columns, true)),
        ("animatedColumnCounts", counts(&cfg.wallpaper_animated_column_counts)),
        ("animatedFillModes", columns(&cfg.wallpaper_animated_fill_modes, false)),
        ("lockCustom", Bool(cfg.lock_wallpaper_custom)),
        ("lockDir", path(&cfg.lock_wallpaper_dir)),
        ("lockColumns", columns(&cfg.lock_wallpaper_columns, true)),
        ("lockColumnCounts", counts(&cfg.lock_wallpaper_column_counts)),
        ("lockFillModes", columns(&cfg.lock_wallpaper_fill_modes, false)),
        ("captureMonitor", Str(cfg.capture_monitor.clone())),
        ("captureColumn", int(cfg.capture_column)),
    ];
    let flags =
        |f: &BTreeMap<String, bool>| Json::Object(f.iter().map(|(name, on)| (name.clone(), Bool(*on))).collect());
    // Written only when present, so a config without them keeps its old shape.
    if !cfg.wallpaper_animated_outputs.is_empty() {
        wallpaper.push(("animatedOutputs", flags(&cfg.wallpaper_animated_outputs)));
    }
    if !cfg.lock_wallpaper_custom_outputs.is_empty() {
        wallpaper.push(("lockCustomOutputs", flags(&cfg.lock_wallpaper_custom_outputs)));
    }
    if !cfg.wallpaper_profiles.is_empty() {
        wallpaper.push(("profiles", profiles(&cfg.wallpaper_profiles)));
    }
    if !cfg.lock_wallpaper_profiles.is_empty() {
        wallpaper.push(("lockProfiles", profiles(&cfg.lock_wallpaper_profiles)));
    }
    if !cfg.wallpaper_animated_profiles.is_empty() {
        wallpaper.push(("animatedProfiles", profiles(&cfg.wallpaper_animated_profiles)));
    }
    let wallpaper = object(wallpaper);
    let source = if cfg.palette_source == PaletteSource::RegionCapture { "region" } else { "default" };
    let palette = object(vec![("source", Str(source.into()))]);
    let mut displays = vec![
        ("defaultOsd".to_string(), Bool(cfg.default_osd)),
        ("defaultNotifications".to_string(), Bool(cfg.default_notifications)),
        ("defaultWallpaper".to_string(), Bool(cfg.default_wallpaper)),
        ("defaultLock".to_string(), Bool(cfg.default_lock)),
    ];
    for (name, ov) in &cfg.monitor_overrides {
        let mo = object(vec![
            ("_enabled", Bool(ov.enabled)),
            ("osd", Bool(ov.osd)),
            ("notifications", Bool(ov.notifications)),
            ("autohide", Bool(ov.autohide)),
            ("barOverride", Bool(ov.bar_override)),
            ("barDisabled", Bool(ov.bar_disabled)),
            ("expandWidgets", Bool(ov.expand_widgets)),
            ("lock", Bool(ov.lock)),
        ]);
        // A monitor named like a reserved key replaces it, as `Json::set` does.
        match displays.iter_mut().find(|(key, _)| key == name) {
            Some(slot) => slot.1 = mo,
            None => displays.push((name.clone(), mo)),
        }
    }
    let v = &cfg.visualizer;
    let shape = if v.visualizer_shape == VisualizerShape::Sphere { "sphere" } else { "bar" };
    let visualizer = object(vec![
        ("fps", int(v.fps)),
        ("particleThin", float(v.particle_thin)),
        ("particleSize", int(v.particle_size)),
        ("fractalComplexity", int(v.fractal_complexity)),
        ("glowDirections", float(v.glow_directions)),
        ("glowQuality", float(v.glow_quality)),
        ("visualizerShape", Str(shape.into())),
    ]);
    let mode = if cfg.rain.mode == RainMode::Stiletto { "stiletto" } else { "matrix" };
    let rain = object(vec![("mode", Str(mode.into())), ("asyncSpeed", Bool(cfg.rain.async_speed))]);
    let mut bar = vec![
        ("autohideEnabled", Bool(cfg.autohide)),
        ("disabled", Bool(cfg.bar_disabled)),
        ("expandWidgets", Bool(cfg.expand_widgets)),
        ("style", Str(cfg.bar_style.name().into())),
    ];
    // Written only when moved from the default, so an untouched file keeps its shape.
    if cfg.bar_zones != default_bar_zones() {
        let zones = BAR_ZONE_KEYS.iter().zip(&cfg.bar_zones);
        let zones = zones.map(|(&key, names)| (key, Json::Array(names.iter().map(|n| Str(n.clone())).collect())));
        bar.push(("layout", object(zones.collect())));
    }
    let bar = object(bar);
    let general = object(vec![
        ("animationsDisabled", Bool(cfg.animations_disabled)),
        ("logoutLogoPath", path(&cfg.logout_logo_path)),
        ("syncCompositorBorders", Bool(cfg.sync_compositor_borders)),
    ]);
    let layout = |layout: &WidgetLayout| {
        layout
            .iter()
            .map(|(name, specs)| {
                let specs = specs.iter().map(|s| {
                    let mut items = vec![("kind", Str(s.kind.name().into())), ("x", float(s.x)), ("y", float(s.y))];
                    if s.kind == WidgetKind::Sticker {
                        items.extend([("w", float(s.w)), ("h", float(s.h)), ("path", path(&s.path))]);
                    }
                    // Written only when not the default, so untouched widgets keep their short shape.
                    if s.scale != 1.0 {
                        items.push(("scale", float(s.scale)));
                    }
                    if s.rotation != 0 {
                        items.push(("rotation", int(s.rotation)));
                    }
                    object(items)
                });
                (name.clone(), Json::Array(specs.collect()))
            })
            .collect::<Vec<_>>()
    };
    let mut widgets = layout(&cfg.desktop_widgets);
    // Written only when there are some, so a file without profiles keeps its old shape.
    if !cfg.widget_profiles.is_empty() {
        let profiles = cfg.widget_profiles.iter().map(|(name, l)| (name.clone(), Json::Object(layout(l)))).collect();
        widgets.push((PROFILES_KEY.to_string(), Json::Object(profiles)));
    }
    let widgets = Json::Object(widgets);
    vec![
        ("ambient", object(vec![("rain", rain), ("visualizer", visualizer)])),
        ("bar", bar),
        ("widgets", widgets),
        ("displays", Json::Object(displays)),
        ("general", general),
        ("palette", palette),
        ("wallpaper", wallpaper),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOME: &str = "/home/tester";

    fn sample_config() -> &'static str {
        r#"{
  "animation": {"disabled": false},
  "bar": {"autohideEnabled": true, "expandWidgets": true, "style": "continuous"},
  "displays": {
    "defaultLock": true,
    "defaultNotifications": true,
    "defaultOsd": false,
    "defaultWallpaper": false,
    "eDP-1": {"_enabled": true, "osd": true, "lock": false}
  },
  "rain": {"asyncSpeed": true, "mode": "stiletto"},
  "visualizer": {"fps": 30, "fractalComplexity": 3, "glowDirections": 16.0, "glowQuality": 6.0, "particleSize": 8, "particleThin": 0.11999999731779099, "visualizerShape": "sphere"},
  "wallpaper": {
    "animatedColumnCounts": {},
    "animatedColumns": {"eDP-1": ["~/clips/a.mp4"]},
    "animatedDir": "~/clips",
    "animatedEnabled": false,
    "animatedFillModes": {"eDP-1": ["crop"]},
    "columnCounts": {"eDP-1": 2},
    "columns": {"eDP-1": ["~/Pictures/a.jpg", "/abs/b.png"]},
    "dir": "~/Pictures",
    "fillModes": {"eDP-1": ["fit", "crop"]},
    "lockColumnCounts": {"eDP-1": 3},
    "lockColumns": {"eDP-1": ["~/Locks/a.jpg"]},
    "lockCustom": true,
    "lockDir": "~/Locks",
    "lockFillModes": {"eDP-1": ["fit"]}
  }
}"#
    }

    fn parse(text: &str) -> Config {
        parse_config_in(text, HOME)
    }

    fn strings(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn config_parse() {
        let defaults = parse("");
        assert_eq!(defaults, Config::with_home(HOME), "empty text gives the defaults");
        assert_eq!(parse("not json"), Config::with_home(HOME), "invalid json gives the defaults");
        assert_eq!(parse("[1,2]"), Config::with_home(HOME), "a non-object gives the defaults");

        let cfg = parse(sample_config());
        assert!(cfg.autohide && cfg.expand_widgets && cfg.bar_style == BarStyle::Continuous, "bar section");
        assert!(!defaults.expand_widgets, "expand widgets defaults off");
        assert!(!cfg.default_osd && !cfg.default_wallpaper && cfg.default_lock, "display defaults");
        let edp = &cfg.monitor_overrides["eDP-1"];
        assert!(edp.enabled && edp.osd && !edp.lock, "monitor override fields");
        assert!(
            edp.bar_override && !edp.bar_disabled && edp.expand_widgets,
            "an override without bar keys follows `_enabled` and the global expand"
        );
        let split = parse(
            r#"{"bar": {"disabled": true}, "displays": {"DP-1": {"_enabled": true, "barOverride": false, "expandWidgets": false}}}"#,
        );
        let dp = &split.monitor_overrides["DP-1"];
        assert!(split.bar_disabled && !dp.bar_override && !dp.expand_widgets, "explicit bar keys win");
        assert_eq!(
            cfg.wallpaper_columns["eDP-1"],
            strings(&["/home/tester/Pictures/a.jpg", "/abs/b.png"]),
            "home is expanded in columns"
        );
        assert!(
            cfg.wallpaper_dir == "/home/tester/Pictures" && cfg.wallpaper_animated_dir == "/home/tester/clips",
            "home is expanded in directories"
        );
        assert!(
            cfg.wallpaper_column_counts["eDP-1"] == 2 && cfg.wallpaper_fill_modes["eDP-1"] == strings(&["fit", "crop"]),
            "counts and fill modes"
        );
        assert!(
            cfg.lock_wallpaper_custom
                && cfg.lock_wallpaper_dir == "/home/tester/Locks"
                && cfg.lock_wallpaper_columns["eDP-1"] == strings(&["/home/tester/Locks/a.jpg"])
                && cfg.lock_wallpaper_column_counts["eDP-1"] == 3
                && cfg.lock_wallpaper_fill_modes["eDP-1"] == strings(&["fit"]),
            "lock wallpaper keys load beside the desktop ones"
        );
        assert!(
            !defaults.lock_wallpaper_custom
                && defaults.lock_wallpaper_dir == defaults.wallpaper_dir
                && defaults.lock_wallpaper_columns.is_empty(),
            "the lock wallpaper defaults to Auto with the pictures directory"
        );

        let legacy = parse(r#"{"palette": {"source": "region", "scheme": "dark"}}"#);
        assert_eq!(
            legacy.palette_source,
            PaletteSource::RegionCapture,
            "a config with the retired scheme key still loads"
        );

        assert_eq!(parse(r#"{"bar": {"style": "pop"}}"#).bar_style, BarStyle::Pop, "the pop style parses");
        assert_eq!(
            parse(r#"{"bar": {"style": "classic"}}"#).bar_style,
            BarStyle::Continuous,
            "an unknown style falls back"
        );
        assert!(parse(r#"{"qixing": {"autohideEnabled": true}}"#).autohide, "legacy section names still load");
        assert!(!parse(r#"{"displays": {"defaultSpark": false}}"#).default_osd, "legacy display keys still load");
        let grouped = parse(
            r#"{
        "general": {"animationsDisabled": true},
        "displays": {"idle": {"enabled": false, "ambientTimeoutSeconds": 20}},
        "ambient": {"rain": {"mode": "stiletto"}, "visualizer": {"fps": 30}}}"#,
        );
        assert!(grouped.animations_disabled, "the general section loads");
        assert!(!grouped.monitor_overrides.contains_key("idle"), "a retired idle block is not read as a monitor");
        assert!(
            parse(r#"{"animation": {"disabled": true}, "rain": {"mode": "stiletto"}}"#).animations_disabled,
            "the previous top-level sections still load"
        );
        assert!(!parse(r#"{"bar": {"autohideEnabled": "yes"}}"#).autohide, "a wrongly typed value keeps the default");
        let capture = parse(r#"{"wallpaper": {"captureMonitor": "eDP-1", "captureColumn": 1}}"#);
        assert!(capture.capture_monitor == "eDP-1" && capture.capture_column == 1);
        assert!(cfg.rain.mode == RainMode::Stiletto && cfg.rain.async_speed, "rain");
        assert!(cfg.visualizer.visualizer_shape == VisualizerShape::Sphere && cfg.visualizer.fps == 30, "visualizer");
        assert!(
            grouped.rain.mode == RainMode::Stiletto && grouped.visualizer.fps == 30,
            "rain and visualizer load from the ambient section"
        );
        assert_eq!(
            parse(r#"{"rain": {"mode": "stiletto"}}"#).rain.mode,
            RainMode::Stiletto,
            "the previous top-level rain section still loads"
        );
        assert_eq!(
            parse(r#"{"visualizer": {"fps": 9999, "glowQuality": 100}}"#).visualizer.fps,
            visualizer_config::FPS_MAX,
            "visualizer values are clamped"
        );
    }

    fn serialize(cfg: &Config) -> String {
        serialize_config_in(cfg, HOME)
    }

    #[test]
    fn bar_layout_keys() {
        assert_eq!(parse("{}").bar_zones, default_bar_zones(), "no layout key keeps the default");
        assert!(!serialize(&parse("{}")).contains("\"layout\""), "the default layout is not written");
        let cfg = parse(r#"{"bar": {"layout": {"left": ["time", "nope", "dock"], "right": ["dock", "battery"]}}}"#);
        assert_eq!(
            cfg.bar_zones,
            [strings(&["time", "dock"]), vec![], strings(&["battery"])],
            "unknown names dropped, a repeat stays in its first zone, a missing zone is empty"
        );
        assert_eq!(parse(&serialize(&cfg)).bar_zones, cfg.bar_zones, "a moved layout round-trips");
    }

    #[test]
    fn config_round_trip() {
        let mut cfg = parse(sample_config());
        cfg.palette_source = PaletteSource::RegionCapture;
        cfg.capture_monitor = "eDP-1".into();
        cfg.capture_column = 1;
        let plain = serialize(&cfg);
        assert!(
            !plain.contains("profiles") && !plain.contains("lockProfiles") && !plain.contains("animatedProfiles"),
            "empty profile lists are not written"
        );
        assert!(
            !plain.contains("animatedOutputs") && !plain.contains("lockCustomOutputs"),
            "empty per-output maps are not written"
        );
        cfg.wallpaper_animated_outputs.insert("eDP-1".into(), true);
        cfg.lock_wallpaper_custom_outputs.insert("HDMI-1".into(), false);
        let saved = WallpaperProfile {
            dir: format!("{HOME}/Pictures/Night"),
            columns: [("eDP-1".to_string(), strings(&[&format!("{HOME}/Pictures/Night/a.png")]))].into(),
            column_counts: [("eDP-1".to_string(), 2)].into(),
            fill_modes: [("eDP-1".to_string(), strings(&["fit"]))].into(),
        };
        cfg.wallpaper_profiles.insert("Night".into(), saved.clone());
        cfg.lock_wallpaper_profiles
            .insert("Calm".into(), WallpaperProfile { dir: "/locks".into(), ..WallpaperProfile::default() });
        cfg.wallpaper_animated_profiles
            .insert("Loop".into(), WallpaperProfile { dir: "/clips".into(), ..WallpaperProfile::default() });
        assert!(serialize(&cfg).contains("~/Pictures/Night/a.png"), "profile paths collapse home");
        let retired = parse(
            r#"{"wallpaper": {"rotations": {"eDP-1": ["90"]}, "lockRotations": {"eDP-1": ["180"]}, "profiles": {"Night": {"dir": "/n", "rotations": {"eDP-1": ["270"]}}}}}"#,
        );
        assert!(!serialize(&retired).contains("otations"), "retired rotation keys are not written back");
        let round = parse(&serialize(&cfg));
        assert!(
            round.wallpaper_profiles["Night"] == saved
                && round.lock_wallpaper_profiles["Calm"].dir == "/locks"
                && round.wallpaper_animated_profiles["Loop"].dir == "/clips",
            "profiles round-trip"
        );
        assert!(
            round.wallpaper_animated_outputs["eDP-1"] && !round.lock_wallpaper_custom_outputs["HDMI-1"],
            "per-output switches round-trip"
        );
        let legacy = parse(r#"{"palette": {"source": "region", "scheme": "dark"}}"#);
        assert!(!serialize(&legacy).contains("scheme"), "the retired scheme key is not written back");
        assert_eq!(round.palette_source, PaletteSource::RegionCapture, "the palette source round-trips");
        assert!(round.capture_monitor == "eDP-1" && round.capture_column == 1, "region capture round-trips");
        assert_eq!(round, cfg, "serialize then parse round-trips");
        assert_eq!(serialize(&round), serialize(&cfg), "serialization is stable");
        let text = serialize(&cfg);
        assert!(
            text.contains("\"autohideEnabled\": true") && text.contains("\"expandWidgets\": true"),
            "bar keys are written"
        );
        assert!(text.contains("~/Pictures/a.jpg"), "home is collapsed when saving");
        assert!(
            text.contains("\"lockCustom\": true") && text.contains("~/Locks/a.jpg"),
            "lock wallpaper keys are written"
        );
        assert!(text.contains("\"particleThin\": 0.12"), "floats are written in their shortest form");
        let grouped = parse(
            r#"{"general": {"animationsDisabled": true}, "ambient": {"rain": {"mode": "stiletto"}, "visualizer": {"fps": 30}}}"#,
        );
        assert_eq!(parse(&serialize(&grouped)), grouped, "the grouped layout round-trips");

        // The expected file for the same fixture, byte for byte.
        let expected = include_str!("testdata/serialized.json")
            .replace("/usr/share/astralia-shell/wallpaper/default.jpg", &default_wallpaper_path());
        assert_eq!(serialize(&parse(sample_config())), expected, "the file matches the expected layout");
    }

    #[test]
    fn json_writer_escapes() {
        let mut out = String::new();
        write_string(&mut out, "a\"b\\c\nd\u{1}é");
        assert_eq!(out, r#""a\"b\\c\nd\u0001é""#);
        let mut out = String::new();
        write_number(&mut out, 0.5);
        write_number(&mut out, -3.0);
        write_number(&mut out, f64::NAN);
        assert_eq!(out, "0.5-3null");
    }

    #[test]
    fn config_parse_tolerates_garbage() {
        assert_eq!(parse_config("not json"), Config::default());
        let c = parse(r#"{"bar": {"autohideEnabled": "yes"}, "general": {"animationsDisabled": true}, "displays": 7}"#);
        assert!(!c.autohide && c.animations_disabled && c.monitor_overrides.is_empty());
        let c = parse(
            r#"{"displays": {"eDP-1": {"_enabled": 1}}, "wallpaper": {"columns": {"a": [1, "x"]}, "columnCounts": {"a": "2"}}}"#,
        );
        assert!(!c.monitor_overrides["eDP-1"].enabled);
        assert!(c.wallpaper_columns["a"] == strings(&["x"]) && c.wallpaper_column_counts.is_empty());
    }

    #[test]
    fn monitor_overrides() {
        let mut cfg = Config::with_home(HOME);
        assert_eq!(osd_enabled_for(&cfg, "DP-1"), cfg.default_osd, "default osd");
        assert_eq!(notifications_enabled_for(&cfg, "DP-1"), cfg.default_notifications, "default notifications");
        assert_eq!(autohide_enabled_for(&cfg, "DP-1"), cfg.autohide, "default autohide");
        cfg.monitor_overrides.insert(
            "DP-1".into(),
            MonitorOverride { enabled: false, osd: false, notifications: false, autohide: true, ..Default::default() },
        );
        assert_eq!(osd_enabled_for(&cfg, "DP-1"), cfg.default_osd, "a disabled override is ignored");
        cfg.monitor_overrides.get_mut("DP-1").unwrap().enabled = true;
        assert!(!osd_enabled_for(&cfg, "DP-1") && !notifications_enabled_for(&cfg, "DP-1"), "an enabled override wins");
        assert_eq!(autohide_enabled_for(&cfg, "DP-1"), cfg.autohide, "the display override does not cover the bar");
        let o = cfg.monitor_overrides.get_mut("DP-1").unwrap();
        o.bar_override = true;
        o.bar_disabled = true;
        o.expand_widgets = true;
        assert!(
            autohide_enabled_for(&cfg, "DP-1") && bar_disabled_for(&cfg, "DP-1") && expand_widgets_for(&cfg, "DP-1"),
            "the bar override wins"
        );
        assert!(
            !bar_disabled_for(&cfg, "HDMI-1") && expand_widgets_for(&cfg, "HDMI-1") == cfg.expand_widgets,
            "other outputs keep the bar defaults"
        );
        cfg.monitor_overrides.get_mut("DP-1").unwrap().enabled = false;
        assert!(bar_disabled_for(&cfg, "DP-1"), "the bar override stands without the display override");
        cfg.monitor_overrides.get_mut("DP-1").unwrap().enabled = true;
        assert_eq!(osd_enabled_for(&cfg, "HDMI-1"), cfg.default_osd, "other outputs keep the default");
        assert_eq!(lock_enabled_for(&cfg, "HDMI-1"), cfg.default_lock, "default lock");
        cfg.monitor_overrides.get_mut("DP-1").unwrap().lock = false;
        assert!(!lock_enabled_for(&cfg, "DP-1"), "lock override");
    }

    #[test]
    fn desktop_widgets() {
        assert!(!serialize(&parse("{}")).contains("desktop"), "no widgets, no desktop section");
        let cfg = parse(
            r#"{"desktop": {"widgets": {"DP-1": [
                {"kind": "clock", "x": 24, "y": 40},
                {"kind": "nope", "x": 1, "y": 1},
                {"kind": "sticker", "x": 300, "y": 10, "w": 120, "path": "~/Pictures/s.png"}
            ], "HDMI-A-1": []}}}"#,
        );
        let dp = &cfg.desktop_widgets["DP-1"];
        assert_eq!(dp.len(), 2, "an unknown kind is dropped");
        assert_eq!((dp[0].kind, dp[0].x, dp[0].y), (WidgetKind::Clock, 24.0, 40.0));
        assert_eq!(
            (dp[1].kind, dp[1].w, dp[1].h),
            (WidgetKind::Sticker, 120.0, STICKER_SIZE),
            "a missing size defaults"
        );
        assert_eq!(dp[1].path, "/home/tester/Pictures/s.png");
        assert!(cfg.desktop_widgets["HDMI-A-1"].is_empty());
        assert!(dp.iter().all(|w| w.scale == 1.0 && w.rotation == 0), "no scale or turn means the defaults");
        let turned = parse(
            r#"{"desktop": {"widgets": {"DP-1": [{"kind": "media", "x": 0, "y": 0, "scale": 9, "rotation": -80}, {"kind": "clock", "x": 0, "y": 0, "scale": 1.5, "rotation": 450}]}}}"#,
        );
        let t = &turned.desktop_widgets["DP-1"];
        assert_eq!(
            (t[0].scale, t[0].rotation),
            (SCALE_MAX, 270),
            "the scale is clamped and the turn rounded to a quarter"
        );
        assert_eq!((t[1].scale, t[1].rotation), (1.5, 90));
        assert_eq!(parse(&serialize(&turned)), turned, "scale and turn round-trip");
        assert!(
            !serialize(&cfg).contains("scale") && !serialize(&cfg).contains("rotation"),
            "defaults are not written"
        );
        let text = serialize(&cfg);
        assert!(text.contains("\"~/Pictures/s.png\""), "the path is written with ~");
        assert_eq!(parse(&text), cfg, "widgets round-trip");
    }

    #[test]
    fn config_split_files() {
        let mut cfg = parse(sample_config());
        cfg.desktop_widgets.insert("DP-1".into(), vec![WidgetSpec::at(WidgetKind::Clock, 1.0, 2.0)]);
        let files = serialize_files_in(&cfg, HOME);
        assert_eq!(parse_files_in(&files, HOME), cfg, "the three files round-trip");
        let (settings, wallpapers, widgets) =
            (files.settings.clone().unwrap(), files.wallpapers.clone().unwrap(), files.widgets.clone().unwrap());
        assert!(
            settings.contains("\"bar\"") && !settings.contains("\"wallpaper\"") && !settings.contains("\"desktop\""),
            "settings.json has neither split section"
        );
        assert!(
            wallpapers.trim_start().starts_with('{') && wallpapers.contains("\"lockDir\": \"~/Locks\""),
            "wallpapers.json is the bare section, paths with ~"
        );
        assert!(widgets.contains("\"DP-1\"") && !widgets.contains("\"widgets\""), "widgets.json is the bare map");

        let mut moved = cfg.clone();
        moved.desktop_widgets.get_mut("DP-1").unwrap()[0].x = 50.0;
        let next = serialize_files_in(&moved, HOME);
        assert!(
            next.settings == files.settings && next.wallpapers == files.wallpapers && next.widgets != files.widgets,
            "a widget edit changes widgets.json only"
        );

        let only_settings = ConfigFiles { settings: files.settings.clone(), ..ConfigFiles::default() };
        let partial = parse_files_in(&only_settings, HOME);
        assert!(
            partial.desktop_widgets.is_empty()
                && partial.wallpaper_dir == Config::with_home(HOME).wallpaper_dir
                && partial.autohide,
            "missing files are empty"
        );
        let broken = ConfigFiles { widgets: Some("[1]".into()), ..only_settings };
        assert_eq!(parse_files_in(&broken, HOME), partial, "a broken file is ignored");
        assert_eq!(parse_files_in(&ConfigFiles::default(), HOME), Config::with_home(HOME), "no files, the defaults");
    }

    #[test]
    fn widget_profiles() {
        let mut cfg = parse(
            r#"{"desktop": {"widgets": {"DP-1": [{"kind": "clock", "x": 56, "y": 116}], "HDMI-A-1": [{"kind": "media", "x": 1, "y": 1}]}}}"#,
        );
        assert!(cfg.widget_profiles.is_empty() && !serialize(&cfg).contains("profiles"), "no profiles, none written");
        widget_profile_save(&mut cfg, "  Keqing ");
        widget_profile_save(&mut cfg, "   ");
        assert!(cfg.widget_profiles.keys().eq(["Keqing"]), "the name is trimmed and a blank one ignored");
        assert_eq!(cfg.widget_profiles["Keqing"], cfg.desktop_widgets, "it holds every output's list");

        let files = serialize_files_in(&cfg, HOME);
        let back = parse_files_in(&files, HOME);
        assert_eq!(back, cfg, "profiles round-trip through widgets.json");
        assert!(!back.desktop_widgets.contains_key("profiles"), "the profiles key is not an output");

        // Moved on DP-1, and a new output gained widgets since: loading restores DP-1 only.
        cfg.desktop_widgets.get_mut("DP-1").unwrap()[0].x = 300.0;
        cfg.desktop_widgets.insert("DP-3".into(), vec![WidgetSpec::at(WidgetKind::Sysmon, 5.0, 5.0)]);
        cfg.widget_profiles.get_mut("Keqing").unwrap().remove("HDMI-A-1");
        cfg.desktop_widgets.get_mut("HDMI-A-1").unwrap()[0].x = 9.0;
        assert!(widget_profile_load(&mut cfg, "Keqing"));
        assert_eq!(cfg.desktop_widgets["DP-1"][0].x, 56.0, "DP-1 is back");
        assert!(
            cfg.desktop_widgets.contains_key("DP-3") && cfg.desktop_widgets["HDMI-A-1"][0].x == 9.0,
            "outputs the profile does not name are left alone"
        );
        assert!(!widget_profile_load(&mut cfg, "Nope"), "an unknown profile loads nothing");
        widget_profile_delete(&mut cfg, "Keqing");
        assert!(cfg.widget_profiles.is_empty());
    }

    #[test]
    fn default_wallpaper_exists() {
        assert!(std::path::Path::new(&default_wallpaper_path()).exists());
    }
}
