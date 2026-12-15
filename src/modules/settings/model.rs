//! The settings state: the tabs, the page shown and its fade, the focused field, the wallpaper
//! pickers, and every edit sent to the config.

use std::cell::{Cell, Ref, RefCell};
use std::rc::{Rc, Weak};
use std::time::Instant;

use crate::base::animation::{AnimationManager, Easing, Value, value, writer};
use crate::base::input::{Clipboard, KeyEvent, KeyKind};
use crate::base::paths::home;
use crate::config::file::{collapse_home, expand_home};
use crate::config::settings::{
    BAR_SLOTS, BarStyle, Config, MonitorOverride, PaletteSource, RainMode, VisualizerParams, VisualizerShape,
    default_bar_zones, widget_profile_delete, widget_profile_load, widget_profile_save,
};
use crate::config::settings_config as cfg;
use crate::config::visualizer_config as vis;
use crate::render::geometry::Rect;
use crate::render::icons;
use crate::render::scroll_sequence::{ScrollSequence, ScrollTimings};
use crate::render::text_input::{InputKey, TextInput};
use crate::service::runtime;
use crate::service::settings::ConfigStore;
use crate::service::wallpaper::{
    WallpaperSlot, wallpaper_animated_for, wallpaper_column_count, wallpaper_desktop_slot, wallpaper_list_files,
    wallpaper_lock_custom_for, wallpaper_profile_delete, wallpaper_profile_load, wallpaper_profile_save,
    wallpaper_profiles, wallpaper_set_animated, wallpaper_set_column, wallpaper_set_column_count,
    wallpaper_set_fill_mode, wallpaper_set_lock_custom, wallpaper_slot_dir,
};

const OWNER_SEQUENCE: u64 = 30;
const OWNER_TAB_FADE: u64 = 20;
const OWNER_FIELD_ANIM: u64 = 10000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Ambient,
    Bar,
    Displays,
    General,
    Lock,
    Wallpaper,
    Palette,
    Launcher,
    Widgets,
}

impl Tab {
    const ALL: [Tab; 9] = [
        Tab::Ambient,
        Tab::Bar,
        Tab::Displays,
        Tab::General,
        Tab::Lock,
        Tab::Wallpaper,
        Tab::Palette,
        Tab::Launcher,
        Tab::Widgets,
    ];

    pub fn from_index(i: i32) -> Option<Tab> {
        usize::try_from(i).ok().and_then(|i| Tab::ALL.get(i).copied())
    }
}

#[derive(Clone, Copy, Debug)]
pub struct TabInfo {
    pub tab: Tab,
    pub label: &'static str,
    pub icon: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    None,
    WallpaperDir,
    WallpaperAnimatedDir,
    LockWallpaperDir,
    VisualizerFps,
    VisualizerThin,
    VisualizerSize,
    VisualizerComplexity,
    VisualizerGlowDirections,
    VisualizerGlowQuality,
    ProfileName,
    LockProfileName,
    WidgetProfileName,
    AnimatedProfileName,
}

impl Field {
    const ALL: [Field; 14] = [
        Field::None,
        Field::WallpaperDir,
        Field::WallpaperAnimatedDir,
        Field::LockWallpaperDir,
        Field::VisualizerFps,
        Field::VisualizerThin,
        Field::VisualizerSize,
        Field::VisualizerComplexity,
        Field::VisualizerGlowDirections,
        Field::VisualizerGlowQuality,
        Field::ProfileName,
        Field::LockProfileName,
        Field::WidgetProfileName,
        Field::AnimatedProfileName,
    ];

    pub fn from_index(i: i32) -> Field {
        usize::try_from(i).ok().and_then(|i| Field::ALL.get(i).copied()).unwrap_or(Field::None)
    }
}

/// What a click on a region does; `a` and `b` carry its arguments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Close,
    Tab,
    Menu,
    DisplaysMonitor,
    ToggleOverride,
    ToggleOsd,
    ToggleNotifications,
    ToggleLock,
    ToggleAutohide,
    ToggleExpandWidgets,
    BarMonitor,
    ToggleBarOverride,
    ToggleBarDisabled,
    BarStyle,
    RainMode,
    RainAsync,
    VisualizerShape,
    VisualizerReset,
    AnimationDisable,
    WallpaperDefault,
    WallpaperAnimated,
    LockWallpaperMode,
    WallpaperRegion,
    WallpaperPick,
    WallpaperCount,
    WallpaperRemove,
    WallpaperFill,
    WallpaperRescan,
    ProfileLoad,
    ProfileSave,
    ProfileDelete,
    DropdownToggle,
    DropdownDismiss,
    CapturePick,
    PaletteSource,
    FieldFocus,
    /// A bar slot chip, `a` its lane and `b` its place there: a press picks it up.
    BarChip,
    BarLayoutReset,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Region {
    pub rect: Rect,
    pub act: Act,
    pub a: i32,
    pub b: i32,
}

impl Region {
    fn contains(&self, x: f64, y: f64) -> bool {
        let r = self.rect;
        r.w > 0.0 && x >= f64::from(r.x) && x < f64::from(r.x + r.w) && y >= f64::from(r.y) && y < f64::from(r.y + r.h)
    }
}

/// The Bar tab's lanes: left, centre, right, then the slots off the bar.
pub const BAR_LANES: usize = 4;

/// The slot names in `lane`; the last lane holds every slot on no zone.
pub fn bar_lane_names(config: &Config, lane: usize) -> Vec<String> {
    match config.bar_zones.get(lane) {
        Some(zone) => zone.clone(),
        None => BAR_SLOTS
            .iter()
            .filter(|n| !config.bar_zones.iter().flatten().any(|z| z == *n))
            .map(|n| n.to_string())
            .collect(),
    }
}

/// Takes `name` out of every zone and, unless `lane` is the off lane, puts it at `index` there.
pub fn move_bar_slot(config: &mut Config, name: &str, lane: usize, index: usize) {
    for zone in &mut config.bar_zones {
        zone.retain(|n| n != name);
    }
    if let Some(zone) = config.bar_zones.get_mut(lane) {
        zone.insert(index.min(zone.len()), name.to_string());
    }
}

/// Where a drop at `x`, `y` lands among a lane's wrapped `chips`: before the first one not passed.
pub fn drop_index(chips: &[Rect], x: f32, y: f32) -> usize {
    chips.iter().take_while(|c| c.y + c.h < y || (c.y <= y && x > c.x + c.w / 2.0)).count()
}

/// A bar slot chip being dragged across the lanes.
#[derive(Clone, Debug, PartialEq)]
pub struct BarDrag {
    pub name: String,
    /// The pointer's offset into the chip when it was picked up.
    pub grab: (f32, f32),
    pub at: (f32, f32),
}

/// A lane as last drawn: its box and its chips' names and boxes, for the drop.
#[derive(Clone, Debug, Default)]
pub struct BarLane {
    pub rect: Rect,
    pub chips: Vec<(String, Rect)>,
}

impl BarLane {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        let r = self.rect;
        x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h
    }

    /// The other chips' boxes, so a chip moved within its lane counts from where it will land.
    pub fn others(&self, name: &str) -> Vec<Rect> {
        self.chips.iter().filter(|(n, _)| n != name).map(|(_, r)| *r).collect()
    }
}

/// Whether the animated wallpaper of a monitor column decodes on the CPU.
pub type CpuFallback = Box<dyn Fn(&str, i32) -> bool>;

/// Where the settings read and write the config, and what they ask the backend.
pub struct Hooks {
    pub store: Rc<dyn ConfigStore>,
    pub monitors: Box<dyn Fn() -> Vec<String>>,
    pub focused_monitor: Box<dyn Fn() -> String>,
    pub cpu_fallback: CpuFallback,
}

/// One wallpaper grid: the scanned folder, and the column it sets.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WallpaperPicker {
    pub dir: String,
    pub scanning: bool,
    pub files: Vec<String>,
    pub generation: u64,
    pub region: String,
    pub column: i32,
    pub scroll: f32,
    pub grid_width: f32,
    pub grid_height: f32,
}

const TABS: [TabInfo; 9] = [
    TabInfo { tab: Tab::General, label: "General", icon: icons::ADJUSTMENTS },
    TabInfo { tab: Tab::Ambient, label: "Ambient", icon: icons::WAVE_SINE },
    TabInfo { tab: Tab::Bar, label: "Bar", icon: icons::LAYOUT_NAVBAR },
    TabInfo { tab: Tab::Palette, label: "Color Palette", icon: icons::PALETTE_ICON },
    TabInfo { tab: Tab::Displays, label: "Displays", icon: icons::DEVICE_DESKTOP },
    TabInfo { tab: Tab::Launcher, label: "Launcher", icon: icons::APPS },
    TabInfo { tab: Tab::Lock, label: "Lock Screen", icon: icons::LOCK },
    TabInfo { tab: Tab::Wallpaper, label: "Wallpaper", icon: icons::WALLPAPER },
    TabInfo { tab: Tab::Widgets, label: "Widgets", icon: icons::APP_WINDOW },
];

pub fn all_tabs() -> &'static [TabInfo] {
    &TABS
}

fn slot_from(value: i32) -> WallpaperSlot {
    match value {
        1 => WallpaperSlot::Animated,
        2 => WallpaperSlot::Lock,
        _ => WallpaperSlot::Still,
    }
}

/// A list of named profiles: each wallpaper slot's, and the widget layouts'. As `i32` it is the
/// `b` of a profile region.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfileSet {
    Still,
    Lock,
    Widgets,
    Animated,
}

impl ProfileSet {
    fn from_flag(value: i32) -> ProfileSet {
        match value {
            1 => ProfileSet::Lock,
            2 => ProfileSet::Widgets,
            3 => ProfileSet::Animated,
            _ => ProfileSet::Still,
        }
    }

    /// The wallpaper slot it saves, `None` for widgets.
    pub fn slot(self) -> Option<WallpaperSlot> {
        match self {
            ProfileSet::Still => Some(WallpaperSlot::Still),
            ProfileSet::Lock => Some(WallpaperSlot::Lock),
            ProfileSet::Widgets => None,
            ProfileSet::Animated => Some(WallpaperSlot::Animated),
        }
    }

    /// The field its profile name is typed into.
    pub fn field(self) -> Field {
        match self {
            ProfileSet::Still => Field::ProfileName,
            ProfileSet::Lock => Field::LockProfileName,
            ProfileSet::Widgets => Field::WidgetProfileName,
            ProfileSet::Animated => Field::AnimatedProfileName,
        }
    }

    /// The saved profiles' names, in order.
    pub fn names(self, config: &Config) -> Vec<String> {
        match self.slot() {
            Some(slot) => wallpaper_profiles(config, slot).keys().cloned().collect(),
            None => config.widget_profiles.keys().cloned().collect(),
        }
    }
}

/// The profile list whose name `field` edits.
fn profile_set(field: Field) -> Option<ProfileSet> {
    [ProfileSet::Still, ProfileSet::Lock, ProfileSet::Widgets, ProfileSet::Animated]
        .into_iter()
        .find(|s| s.field() == field)
}

/// `value` with three decimals, trailing zeros and point dropped.
fn trim_float(value: f32) -> String {
    let mut text = format!("{value:.3}");
    while text.contains('.') && (text.ends_with('0') || text.ends_with('.')) {
        text.pop();
    }
    text
}

/// The number at the start of `text` after blanks: a sign, digits and, for floats, a fraction.
fn leading_number(text: &str, fraction: bool) -> &str {
    let text = text.trim_start();
    let bytes = text.as_bytes();
    let mut end = usize::from(matches!(bytes.first(), Some(b'+' | b'-')));
    while end < bytes.len() && bytes[end].is_ascii_digit() {
        end += 1;
    }
    if fraction && bytes.get(end) == Some(&b'.') {
        end += 1;
        while end < bytes.len() && bytes[end].is_ascii_digit() {
            end += 1;
        }
    }
    &text[..end]
}

fn parse_int(text: &str) -> Option<i32> {
    leading_number(text, false).parse().ok()
}

fn parse_float(text: &str) -> Option<f32> {
    leading_number(text, true).parse().ok()
}

fn enable_defaults(o: &mut MonitorOverride, config: &Config) {
    o.osd = config.default_osd;
    o.notifications = config.default_notifications;
    o.lock = config.default_lock;
}

fn enable_bar_defaults(o: &mut MonitorOverride, config: &Config) {
    o.autohide = config.autohide;
    o.bar_disabled = config.bar_disabled;
    o.expand_widgets = config.expand_widgets;
}

/// The text a field starts editing with.
pub fn field_text(config: &Config, field: Field) -> String {
    let v = &config.visualizer;
    match field {
        Field::WallpaperDir => collapse_home(&config.wallpaper_dir, &home()),
        Field::WallpaperAnimatedDir => collapse_home(&config.wallpaper_animated_dir, &home()),
        Field::LockWallpaperDir => collapse_home(&config.lock_wallpaper_dir, &home()),
        Field::VisualizerFps => v.fps.to_string(),
        Field::VisualizerThin => trim_float(v.particle_thin),
        Field::VisualizerSize => v.particle_size.to_string(),
        Field::VisualizerComplexity => v.fractal_complexity.to_string(),
        Field::VisualizerGlowDirections => trim_float(v.glow_directions),
        Field::VisualizerGlowQuality => trim_float(v.glow_quality),
        Field::None
        | Field::ProfileName
        | Field::LockProfileName
        | Field::WidgetProfileName
        | Field::AnimatedProfileName => String::new(),
    }
}

/// Stores a field's edited text, clamped; text that does not parse keeps the previous value.
pub fn apply_field(config: &mut Config, field: Field, text: &str) {
    let failed =
        || ::log::error!("settings: could not parse '{text}' for field {}, keeping the previous value", field as i32);
    let int = |min: i32, max: i32| parse_int(text).map(|v| v.clamp(min, max));
    let float = |min: f32, max: f32| parse_float(text).map(|v| v.clamp(min, max));
    match field {
        Field::WallpaperDir => config.wallpaper_dir = expand_home(text, &home()),
        Field::WallpaperAnimatedDir => config.wallpaper_animated_dir = expand_home(text, &home()),
        Field::LockWallpaperDir => config.lock_wallpaper_dir = expand_home(text, &home()),
        Field::VisualizerFps => match int(vis::FPS_MIN, vis::FPS_MAX) {
            Some(v) => config.visualizer.fps = v,
            None => failed(),
        },
        Field::VisualizerThin => match float(vis::PARTICLE_THIN_MIN, vis::PARTICLE_THIN_MAX) {
            Some(v) => config.visualizer.particle_thin = v,
            None => failed(),
        },
        Field::VisualizerSize => config.visualizer.particle_size = vis::PARTICLE_SIZE,
        Field::VisualizerComplexity => match int(vis::COMPLEXITY_MIN, vis::COMPLEXITY_MAX) {
            Some(v) => config.visualizer.fractal_complexity = v,
            None => failed(),
        },
        Field::VisualizerGlowDirections => match float(vis::GLOW_DIRECTIONS_MIN, vis::GLOW_DIRECTIONS_MAX) {
            Some(v) => config.visualizer.glow_directions = v,
            None => failed(),
        },
        Field::VisualizerGlowQuality => match float(vis::GLOW_QUALITY_MIN, vis::GLOW_QUALITY_MAX) {
            Some(v) => config.visualizer.glow_quality = v,
            None => failed(),
        },
        // The model keeps the profile name; it is not a config value.
        Field::None
        | Field::ProfileName
        | Field::LockProfileName
        | Field::WidgetProfileName
        | Field::AnimatedProfileName => {}
    }
}

/// Where finished scans wait for the loop; `wake` tells the host to poll.
#[derive(Default)]
struct Inbox {
    scanned: RefCell<Vec<(WallpaperSlot, u64, Vec<String>)>>,
    wake: RefCell<Option<Rc<dyn Fn()>>>,
}

fn deliver(inbox: &Weak<Inbox>, slot: WallpaperSlot, generation: u64, found: Vec<String>) {
    let Some(inbox) = inbox.upgrade() else { return };
    inbox.scanned.borrow_mut().push((slot, generation, found));
    let wake = inbox.wake.borrow().clone();
    if let Some(wake) = wake {
        wake();
    }
}

pub struct Model {
    hooks: Hooks,
    inbox: Rc<Inbox>,
    animations: AnimationManager,
    sequence: ScrollSequence,
    tabs: Vec<TabInfo>,
    regions: Vec<Region>,
    bar_lanes: Vec<BarLane>,
    bar_drag: Option<BarDrag>,
    dropdown_open: Option<i32>,
    panel: Rect,
    open: bool,
    active: Tab,
    pending: Tab,
    menu: bool,
    pending_menu: bool,
    tab_alpha: Value,
    /// Set when the fade-out of a tab switch ends; the switch then takes effect.
    tab_swap: Rc<Cell<bool>>,
    focused: Field,
    input: TextInput,
    monitors: Vec<String>,
    displays_monitor: String,
    bar_monitor: String,
    static_picker: WallpaperPicker,
    animated_picker: WallpaperPicker,
    lock_picker: WallpaperPicker,
    /// The profile name shown per slot: the last one typed, saved or loaded.
    /// The name in each `ProfileSet`'s name field.
    profile_name: [String; 4],
    /// Set when the close sequence ends.
    sequence_done: Rc<Cell<bool>>,
    close_request: bool,
    closed: bool,
}

impl Model {
    pub fn new(hooks: Hooks) -> Model {
        let tabs = all_tabs().to_vec();
        Model {
            hooks,
            inbox: Rc::default(),
            animations: AnimationManager::default(),
            sequence: ScrollSequence::new(OWNER_SEQUENCE, ScrollTimings::default()),
            tabs,
            regions: Vec::new(),
            bar_lanes: Vec::new(),
            bar_drag: None,
            dropdown_open: None,
            panel: Rect::default(),
            open: false,
            active: Tab::Wallpaper,
            pending: Tab::Wallpaper,
            menu: true,
            pending_menu: true,
            tab_alpha: value(1.0),
            tab_swap: Rc::default(),
            focused: Field::None,
            input: TextInput::new(OWNER_FIELD_ANIM),
            monitors: Vec::new(),
            displays_monitor: String::new(),
            bar_monitor: String::new(),
            static_picker: WallpaperPicker::default(),
            animated_picker: WallpaperPicker::default(),
            lock_picker: WallpaperPicker::default(),
            profile_name: Default::default(),
            sequence_done: Rc::default(),
            close_request: false,
            closed: false,
        }
    }

    /// Called when a scan lands, so the host polls.
    pub fn set_wake(&mut self, wake: Rc<dyn Fn()>) {
        *self.inbox.wake.borrow_mut() = Some(wake.clone());
        self.input.set_wake(wake);
    }

    pub fn set_clipboard(&mut self, clipboard: Option<Rc<dyn Clipboard>>) {
        self.input.set_clipboard(clipboard);
    }

    pub fn open(&mut self) {
        self.open = true;
        self.dropdown_open = None;
        self.active = Tab::Wallpaper;
        self.pending = Tab::Wallpaper;
        self.menu = true;
        self.pending_menu = true;
        self.tab_swap.set(false);
        self.animations.cancel_owner(OWNER_TAB_FADE);
        self.tab_alpha.set(1.0);
        self.sequence_done.set(false);
        self.sequence.open(&mut self.animations);
        self.sync();
    }

    /// Commits the focused field and plays the close; the model closes when the scroll has dropped.
    pub fn close(&mut self) {
        if !self.open || self.sequence.closing() {
            return;
        }
        self.commit_field();
        let done = self.sequence_done.clone();
        self.sequence.close(&mut self.animations, Some(Box::new(move || done.set(true))));
        self.settle();
    }

    /// Closes at once, without the sequence.
    pub fn fast_close(&mut self) {
        if !self.open {
            return;
        }
        self.commit_field();
        for owner in [OWNER_SEQUENCE, OWNER_SEQUENCE + 1, OWNER_SEQUENCE + 2, OWNER_TAB_FADE] {
            self.animations.cancel_owner(owner);
        }
        self.sequence_done.set(true);
        self.settle();
    }

    pub fn tick(&mut self, now: Instant) {
        self.animations.tick(now);
        self.settle();
    }

    /// Runs what tween ends asked for: a tab switch, or the end of the close.
    fn settle(&mut self) {
        if self.tab_swap.replace(false) {
            self.menu = self.pending_menu;
            self.active = self.pending;
            self.sync();
        }
        if !self.sequence_done.replace(false) {
            return;
        }
        self.open = false;
        for slot in [WallpaperSlot::Still, WallpaperSlot::Animated, WallpaperSlot::Lock] {
            let picker = self.picker_mut(slot);
            picker.files.clear();
            picker.dir.clear();
            picker.generation += 1;
            picker.scanning = false;
        }
        self.closed = true;
    }

    /// True once after the settings asked to close; the host closes them.
    pub fn take_close_request(&mut self) -> bool {
        std::mem::take(&mut self.close_request)
    }

    /// True once after the settings closed; the host gives the input back.
    pub fn take_closed(&mut self) -> bool {
        std::mem::take(&mut self.closed)
    }

    /// Clears the regions of the last frame; the view adds this frame's.
    pub fn begin_frame(&mut self) {
        self.regions.clear();
        self.bar_lanes.clear();
    }

    pub fn add_region(&mut self, rect: Rect, act: Act, a: i32, b: i32) {
        self.regions.push(Region { rect, act, a, b });
    }

    /// A region that wins over every one added before it.
    pub fn add_region_front(&mut self, rect: Rect, act: Act, a: i32, b: i32) {
        self.regions.insert(0, Region { rect, act, a, b });
    }

    pub fn add_bar_lane(&mut self, lane: BarLane) {
        self.bar_lanes.push(lane);
    }

    pub fn bar_drag(&self) -> Option<&BarDrag> {
        self.bar_drag.as_ref()
    }

    /// The lane under the dragged chip and where in it the chip would land.
    pub fn bar_drop(&self) -> Option<(usize, usize)> {
        let drag = self.bar_drag.as_ref()?;
        let (x, y) = drag.at;
        let lane = self.bar_lanes.iter().position(|l| l.contains(x, y))?;
        Some((lane, drop_index(&self.bar_lanes[lane].others(&drag.name), x, y)))
    }

    /// True when a chip is being dragged, so the page repaints.
    pub fn bar_drag_to(&mut self, x: f32, y: f32) -> bool {
        self.bar_drag.as_mut().map(|d| d.at = (x, y)).is_some()
    }

    pub fn dropdown_open(&self) -> Option<i32> {
        self.dropdown_open
    }

    pub fn set_panel(&mut self, panel: Rect) {
        self.panel = panel;
    }

    /// The slot the wallpaper tab edits now: the one its selected monitor shows.
    pub fn desktop_slot(&self) -> WallpaperSlot {
        wallpaper_desktop_slot(&self.config(), &self.static_picker.region)
    }

    /// The monitor the lock tab edits.
    pub fn lock_monitor(&self) -> &str {
        &self.lock_picker.region
    }

    /// Re-reads the monitors, keeps each picker on a monitor and column that exist, and scans the
    /// shown picker's folder when it changed.
    pub fn sync(&mut self) {
        self.monitors = (self.hooks.monitors)().into_iter().filter(|n| !n.is_empty()).collect();
        self.monitors.sort();
        let known = |monitors: &[String], name: &str| monitors.iter().any(|m| m == name);
        for selected in [&mut self.displays_monitor, &mut self.bar_monitor] {
            if !selected.is_empty() && !known(&self.monitors, selected) {
                selected.clear();
            }
        }
        let focused = (self.hooks.focused_monitor)();
        let store = self.hooks.store.clone();
        let current = store.config();
        for slot in [WallpaperSlot::Still, WallpaperSlot::Animated, WallpaperSlot::Lock] {
            let monitors = self.monitors.clone();
            let picker = self.picker_mut(slot);
            if monitors.len() == 1 {
                picker.region = monitors[0].clone();
            } else if picker.region.is_empty() || !known(&monitors, &picker.region) {
                picker.region = if known(&monitors, &focused) {
                    focused.clone()
                } else {
                    monitors.first().cloned().unwrap_or_default()
                };
            }
            let count =
                if picker.region.is_empty() { 1 } else { wallpaper_column_count(&current, &picker.region, slot) };
            picker.column = picker.column.clamp(0, count - 1);
        }
        drop(current);
        self.scan_shown();
    }

    /// Scans the folder of the slot the open tab shows, when it changed.
    fn scan_shown(&mut self) {
        if !self.open || self.sequence.closing() || self.menu {
            return;
        }
        let current = self.hooks.store.config();
        let slot = match self.active {
            Tab::Wallpaper => Some(wallpaper_desktop_slot(&current, &self.static_picker.region)),
            Tab::Lock if wallpaper_lock_custom_for(&current, &self.lock_picker.region) => Some(WallpaperSlot::Lock),
            _ => None,
        };
        if let Some(slot) = slot {
            let dir = wallpaper_slot_dir(&current, slot).to_string();
            drop(current);
            if self.picker(slot).dir != dir {
                self.scan(slot, dir);
            }
        }
    }

    pub fn rescan(&mut self, slot: WallpaperSlot) {
        let dir = wallpaper_slot_dir(&self.config(), slot).to_string();
        self.scan(slot, dir);
    }

    fn scan(&mut self, slot: WallpaperSlot, dir: String) {
        let picker = self.picker_mut(slot);
        picker.dir.clone_from(&dir);
        picker.scanning = true;
        picker.scroll = 0.0;
        picker.generation += 1;
        let generation = picker.generation;
        let inbox = Rc::downgrade(&self.inbox);
        runtime::spawn(async move {
            let found =
                blocking::unblock(move || wallpaper_list_files(&dir, slot == WallpaperSlot::Animated, cfg::MAX_IMAGES))
                    .await;
            deliver(&inbox, slot, generation, found);
        });
    }

    /// Applies the scans and pastes finished since the last call; true when any arrived.
    pub fn poll(&mut self) -> bool {
        let pasted = self.focused != Field::None && self.input.poll(&mut self.animations);
        let scanned = std::mem::take(&mut *self.inbox.scanned.borrow_mut());
        let any = pasted || !scanned.is_empty();
        for (slot, generation, found) in scanned {
            let picker = self.picker_mut(slot);
            if generation == picker.generation {
                picker.files = found;
                picker.scanning = false;
            }
        }
        any
    }

    fn select_tab(&mut self, tab: Tab) {
        self.go(false, tab);
    }

    fn show_menu(&mut self) {
        self.go(true, self.active);
    }

    /// Fades the page out, switches, and fades the new one in.
    fn go(&mut self, menu: bool, tab: Tab) {
        if if menu { self.pending_menu } else { !self.pending_menu && tab == self.pending } {
            return;
        }
        self.pending_menu = menu;
        self.pending = tab;
        self.dropdown_open = None;
        let (alpha, swap) = (self.tab_alpha.clone(), self.tab_swap.clone());
        let fade_in = move |am: &mut AnimationManager| {
            swap.set(true);
            am.animate(0.0, 1.0, cfg::TAB_FADE_MS, Easing::EaseOutCubic, writer(&alpha), None, OWNER_TAB_FADE);
        };
        self.animations.animate(
            self.tab_alpha.get(),
            0.0,
            cfg::TAB_FADE_MS,
            Easing::EaseOutCubic,
            writer(&self.tab_alpha),
            Some(Box::new(fade_in)),
            OWNER_TAB_FADE,
        );
        self.sync();
        self.settle();
    }

    fn focus_field(&mut self, field: Field) {
        if field == self.focused {
            return;
        }
        self.commit_field();
        self.focused = field;
        let text = match profile_set(field) {
            Some(set) => self.profile_name[set as usize].clone(),
            None => field_text(&self.config(), field),
        };
        self.input.set_text(&mut self.animations, text);
    }

    fn unfocus(&mut self) {
        self.focused = Field::None;
        self.input.clear(&mut self.animations);
    }

    fn commit_field(&mut self) {
        if self.focused == Field::None {
            return;
        }
        let (field, text) = (self.focused, self.input.text().to_string());
        self.unfocus();
        if let Some(set) = profile_set(field) {
            self.profile_name[set as usize] = text.trim().to_string();
            return;
        }
        self.edit(|config| apply_field(config, field, &text));
    }

    fn edit(&mut self, mut apply: impl FnMut(&mut Config)) {
        self.hooks.store.update(&mut apply);
        self.sync();
    }

    /// True when the key was used.
    pub fn key(&mut self, event: &KeyEvent) -> bool {
        if !self.open || self.sequence.closing() {
            return false;
        }
        if self.focused == Field::None {
            match event.kind {
                KeyKind::Escape if !self.pending_menu => self.show_menu(),
                KeyKind::Escape => self.close_request = true,
                KeyKind::Up | KeyKind::Down if !self.pending_menu => {
                    let Some(index) = self.tabs.iter().position(|t| t.tab == self.pending) else {
                        return false;
                    };
                    let index = if event.kind == KeyKind::Down {
                        (index + 1).min(self.tabs.len() - 1)
                    } else {
                        index.saturating_sub(1)
                    };
                    self.select_tab(self.tabs[index].tab);
                }
                _ => return false,
            }
            return true;
        }
        match self.input.key(&mut self.animations, event) {
            InputKey::Edited | InputKey::Moved => {}
            InputKey::Enter => {
                let save = profile_set(self.focused);
                self.commit_field();
                if let Some(set) = save {
                    self.save_profile(set);
                }
            }
            InputKey::Escape => self.unfocus(),
            InputKey::Up | InputKey::Down | InputKey::Tab | InputKey::Ignored => return false,
        }
        // A clipboard that answers at once has queued its paste.
        self.poll();
        true
    }

    pub fn commit_text(&mut self, text: &str) {
        self.input.commit_text(&mut self.animations, text);
    }

    pub fn delete_before(&mut self, count: u32) {
        self.input.delete_before(&mut self.animations, count);
    }

    pub fn set_preedit(&mut self, text: &str) {
        self.input.set_preedit(text);
    }

    /// Blinks the caret of a focused field; true when it changed.
    pub fn toggle_caret(&mut self) -> bool {
        self.focused != Field::None && self.input.toggle_caret()
    }

    /// A press on the focused field at a character `column`.
    pub fn pointer_down(&mut self, column: f32, now: Instant) {
        if self.focused != Field::None {
            self.input.pointer_down(column, now);
        }
    }

    /// True when a drag moved the selection.
    pub fn pointer_drag(&mut self, column: f32) -> bool {
        self.focused != Field::None && self.input.pointer_drag(column)
    }

    /// Ends a text selection, or drops a dragged bar chip; a drop outside every lane changes nothing.
    pub fn pointer_up(&mut self) {
        self.input.pointer_up();
        if let Some((lane, index)) = self.bar_drop()
            && let Some(drag) = self.bar_drag.take()
        {
            self.edit(|config| move_bar_slot(config, &drag.name, lane, index));
        }
        self.bar_drag = None;
    }

    pub fn dragging(&self) -> bool {
        self.input.dragging()
    }

    pub fn clickable(&self, x: f64, y: f64) -> bool {
        self.regions.iter().any(|r| r.contains(x, y))
    }

    /// Runs the first region under the point; outside the card asks to close.
    pub fn click(&mut self, x: f64, y: f64) {
        if !self.open || self.sequence.closing() || !self.sequence.settled() {
            return;
        }
        if let Some(region) = self.regions.iter().find(|r| r.contains(x, y)).copied() {
            if region.act != Act::DropdownToggle {
                self.dropdown_open = None;
            }
            if region.act == Act::BarChip {
                let names = bar_lane_names(&self.config(), region.a as usize);
                if let Some(name) = names.get(region.b as usize) {
                    let (x, y) = (x as f32, y as f32);
                    let grab = (x - region.rect.x, y - region.rect.y);
                    self.bar_drag = Some(BarDrag { name: name.clone(), grab, at: (x, y) });
                }
                return;
            }
            self.dispatch(region);
            return;
        }
        let p = self.panel;
        let inside = x >= f64::from(p.x) && x < f64::from(p.x + p.w) && y >= f64::from(p.y) && y < f64::from(p.y + p.h);
        if !inside {
            self.close_request = true;
        }
    }

    /// Scrolls the wallpaper grid of the page shown by `pixels`.
    pub fn scroll(&mut self, pixels: f32) {
        if !self.open || self.sequence.closing() || !self.sequence.settled() {
            return;
        }
        if self.menu || (self.active != Tab::Wallpaper && self.active != Tab::Lock) {
            return;
        }
        let slot = if self.active == Tab::Wallpaper { self.desktop_slot() } else { WallpaperSlot::Lock };
        let picker = self.picker_mut(slot);
        let inset_h = picker.grid_height - cfg::GRID_INSET * 2.0;
        let columns = cfg::THUMB_COLUMNS as usize;
        let rows = picker.files.len().div_ceil(columns);
        let content = if rows == 0 { 0.0 } else { rows as f32 * (cfg::THUMB_SIZE + cfg::THUMB_GAP) - cfg::THUMB_GAP };
        picker.scroll = (picker.scroll + pixels).clamp(0.0, (content - inset_h).max(0.0));
    }

    fn monitor(&self, index: i32) -> String {
        usize::try_from(index).ok().and_then(|i| self.monitors.get(i)).cloned().unwrap_or_default()
    }

    fn dispatch(&mut self, region: Region) {
        match region.act {
            Act::Close => {
                self.close_request = true;
                return;
            }
            Act::Tab => {
                self.commit_field();
                if let Some(tab) = Tab::from_index(region.a) {
                    self.select_tab(tab);
                }
                return;
            }
            Act::Menu => {
                self.commit_field();
                self.show_menu();
                return;
            }
            Act::FieldFocus => {
                self.focus_field(Field::from_index(region.a));
                return;
            }
            Act::DisplaysMonitor => {
                self.displays_monitor = self.monitor(region.a);
                return;
            }
            Act::BarMonitor => {
                self.bar_monitor = self.monitor(region.a);
                return;
            }
            _ => {}
        }
        self.commit_field();
        let bar = matches!(
            region.act,
            Act::ToggleAutohide | Act::ToggleExpandWidgets | Act::ToggleBarDisabled | Act::ToggleBarOverride
        );
        let target = if bar { self.bar_monitor.clone() } else { self.displays_monitor.clone() };
        let flip = |act: Act, config: &mut Config, o: Option<&mut MonitorOverride>| {
            let value = match (act, o) {
                (Act::ToggleOsd, Some(o)) => &mut o.osd,
                (Act::ToggleOsd, None) => &mut config.default_osd,
                (Act::ToggleNotifications, Some(o)) => &mut o.notifications,
                (Act::ToggleNotifications, None) => &mut config.default_notifications,
                (Act::ToggleLock, Some(o)) => &mut o.lock,
                (Act::ToggleLock, None) => &mut config.default_lock,
                (Act::ToggleAutohide, Some(o)) => &mut o.autohide,
                (Act::ToggleAutohide, None) => &mut config.autohide,
                (Act::ToggleExpandWidgets, Some(o)) => &mut o.expand_widgets,
                (Act::ToggleExpandWidgets, None) => &mut config.expand_widgets,
                (_, Some(o)) => &mut o.bar_disabled,
                (_, None) => &mut config.bar_disabled,
            };
            *value = !*value;
        };
        match region.act {
            Act::ToggleOverride => self.toggle_override(&target, |o| &mut o.enabled, enable_defaults),
            Act::ToggleBarOverride => self.toggle_override(&target, |o| &mut o.bar_override, enable_bar_defaults),
            Act::ToggleOsd
            | Act::ToggleNotifications
            | Act::ToggleLock
            | Act::ToggleAutohide
            | Act::ToggleExpandWidgets
            | Act::ToggleBarDisabled => self.edit(|config| {
                if target.is_empty() {
                    flip(region.act, config, None);
                } else {
                    let mut o = config.monitor_overrides.remove(&target).unwrap_or_default();
                    flip(region.act, config, Some(&mut o));
                    config.monitor_overrides.insert(target.clone(), o);
                }
            }),
            Act::BarStyle => {
                if let Some(&style) = usize::try_from(region.a).ok().and_then(|i| BarStyle::ALL.get(i)) {
                    self.edit(|config| config.bar_style = style);
                }
            }
            Act::RainMode => {
                self.edit(|config| config.rain.mode = if region.a == 1 { RainMode::Stiletto } else { RainMode::Matrix })
            }
            Act::RainAsync => self.edit(|config| config.rain.async_speed = !config.rain.async_speed),
            Act::VisualizerShape => self.edit(|config| {
                config.visualizer.visualizer_shape =
                    if region.a == 1 { VisualizerShape::Sphere } else { VisualizerShape::Bar }
            }),
            Act::VisualizerReset => self.edit(|config| {
                let defaults = VisualizerParams::default();
                let v = &mut config.visualizer;
                match Field::from_index(region.a) {
                    Field::VisualizerFps => v.fps = defaults.fps,
                    Field::VisualizerThin => v.particle_thin = defaults.particle_thin,
                    Field::VisualizerSize => v.particle_size = defaults.particle_size,
                    Field::VisualizerComplexity => v.fractal_complexity = defaults.fractal_complexity,
                    Field::VisualizerGlowDirections => v.glow_directions = defaults.glow_directions,
                    Field::VisualizerGlowQuality => v.glow_quality = defaults.glow_quality,
                    _ => {}
                }
            }),
            Act::AnimationDisable => self.edit(|config| config.animations_disabled = !config.animations_disabled),
            Act::ProfileSave | Act::ProfileLoad | Act::ProfileDelete => self.dispatch_profile(region),
            _ => self.dispatch_wallpaper(region),
        }
    }

    /// Saving, loading and deleting a profile of any `ProfileSet` (the region's `b`).
    fn dispatch_profile(&mut self, region: Region) {
        let set = ProfileSet::from_flag(region.b);
        match region.act {
            Act::ProfileSave => self.save_profile(set),
            Act::ProfileLoad => {
                let Some(name) =
                    usize::try_from(region.a).ok().and_then(|i| set.names(&self.config()).into_iter().nth(i))
                else {
                    return;
                };
                self.edit(|config| {
                    match set.slot() {
                        Some(slot) => _ = wallpaper_profile_load(config, slot, &name),
                        None => _ = widget_profile_load(config, &name),
                    };
                });
                self.profile_name[set as usize] = name;
            }
            Act::ProfileDelete => {
                let name = std::mem::take(&mut self.profile_name[set as usize]);
                self.edit(|config| match set.slot() {
                    Some(slot) => wallpaper_profile_delete(config, slot, &name),
                    None => widget_profile_delete(config, &name),
                });
            }
            _ => {}
        }
    }

    /// Flips the override switch picked by `switch` on `target`; turning it on first copies the
    /// defaults it covers through `copy`.
    fn toggle_override(
        &mut self,
        target: &str,
        switch: fn(&mut MonitorOverride) -> &mut bool,
        copy: fn(&mut MonitorOverride, &Config),
    ) {
        self.edit(|config| {
            let defaults = config.clone();
            let o = config.monitor_overrides.entry(target.to_string()).or_default();
            if !*switch(o) {
                copy(o, &defaults);
            }
            let on = switch(o);
            *on = !*on;
        });
    }

    fn dispatch_wallpaper(&mut self, region: Region) {
        let slot = slot_from(region.b);
        let (picker_region, picker_column) = (self.picker(slot).region.clone(), self.picker(slot).column);
        match region.act {
            Act::WallpaperDefault => self.edit(|config| config.default_wallpaper = !config.default_wallpaper),
            Act::WallpaperAnimated => {
                let monitor = self.static_picker.region.clone();
                if !monitor.is_empty() {
                    self.edit(|config| {
                        let on = !wallpaper_animated_for(config, &monitor);
                        wallpaper_set_animated(config, &monitor, on);
                    });
                }
            }
            Act::LockWallpaperMode => {
                let monitor = self.lock_picker.region.clone();
                if !monitor.is_empty() {
                    self.edit(|config| wallpaper_set_lock_custom(config, &monitor, region.a == 1));
                }
            }
            Act::WallpaperRegion => {
                let monitor = self.monitor(region.a);
                if !monitor.is_empty() {
                    let column = region.b & 0xff;
                    // The still and animated pickers follow one monitor, so picking a monitor can switch the slot shown.
                    let slots: &[WallpaperSlot] = match slot_from(region.b >> 8) {
                        WallpaperSlot::Lock => &[WallpaperSlot::Lock],
                        _ => &[WallpaperSlot::Still, WallpaperSlot::Animated],
                    };
                    for &slot in slots {
                        let target = self.picker_mut(slot);
                        target.region.clone_from(&monitor);
                        target.column = column;
                    }
                    self.scan_shown();
                }
            }
            Act::WallpaperPick => {
                if let Some(path) = usize::try_from(region.a).ok().and_then(|i| self.picker(slot).files.get(i)).cloned()
                {
                    self.edit(|config| wallpaper_set_column(config, &picker_region, picker_column, &path, slot));
                }
            }
            Act::WallpaperRemove => {
                self.edit(|config| wallpaper_set_column(config, &picker_region, picker_column, "", slot))
            }
            Act::WallpaperFill => self.edit(|config| {
                wallpaper_set_fill_mode(
                    config,
                    &picker_region,
                    picker_column,
                    if region.a == 1 { "fit" } else { "crop" },
                    slot,
                )
            }),
            Act::WallpaperCount => self.edit(|config| {
                let count =
                    (wallpaper_column_count(config, &picker_region, slot) + region.a).clamp(1, cfg::MAX_COLUMNS);
                wallpaper_set_column_count(config, &picker_region, count, slot);
            }),
            Act::WallpaperRescan => self.rescan(slot),
            Act::BarChip => {}
            Act::BarLayoutReset => self.edit(|config| config.bar_zones = default_bar_zones()),
            Act::DropdownToggle => {
                self.dropdown_open = if self.dropdown_open == Some(region.a) { None } else { Some(region.a) }
            }
            Act::DropdownDismiss => self.dropdown_open = None,
            Act::CapturePick => {
                let monitor = self.monitor(region.a);
                self.edit(|config| {
                    config.capture_column = if monitor.is_empty() { 0 } else { region.b };
                    config.capture_monitor.clone_from(&monitor);
                });
            }
            Act::PaletteSource => self.edit(|config| {
                config.palette_source =
                    if region.a == 1 { PaletteSource::RegionCapture } else { PaletteSource::DefaultPalette }
            }),
            _ => {}
        }
    }

    pub fn tabs(&self) -> &[TabInfo] {
        &self.tabs
    }

    pub fn active_tab(&self) -> Tab {
        self.active
    }

    pub fn in_menu(&self) -> bool {
        self.menu
    }

    pub fn tab_alpha(&self) -> f32 {
        self.tab_alpha.get()
    }

    pub fn animating(&self) -> bool {
        self.animations.has_active()
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn sequence(&self) -> &ScrollSequence {
        &self.sequence
    }

    pub fn focused(&self) -> Field {
        self.focused
    }

    #[cfg(test)]
    pub fn field(&self) -> &crate::render::text_field::TextFieldState {
        self.input.field()
    }

    pub fn input_mut(&mut self) -> &mut TextInput {
        &mut self.input
    }

    pub fn config(&self) -> Ref<'_, Config> {
        self.hooks.store.config()
    }

    pub fn monitors(&self) -> &[String] {
        &self.monitors
    }

    pub fn displays_monitor(&self) -> &str {
        &self.displays_monitor
    }

    pub fn bar_monitor(&self) -> &str {
        &self.bar_monitor
    }

    pub fn cpu_fallback(&self, monitor: &str, column: i32) -> bool {
        (self.hooks.cpu_fallback)(monitor, column)
    }

    pub fn profile_name(&self, set: ProfileSet) -> &str {
        &self.profile_name[set as usize]
    }

    fn save_profile(&mut self, set: ProfileSet) {
        let name = self.profile_name[set as usize].clone();
        if !name.is_empty() {
            self.edit(|config| match set.slot() {
                Some(slot) => wallpaper_profile_save(config, slot, &name),
                None => widget_profile_save(config, &name),
            });
        }
    }

    pub fn picker(&self, slot: WallpaperSlot) -> &WallpaperPicker {
        match slot {
            WallpaperSlot::Still => &self.static_picker,
            WallpaperSlot::Animated => &self.animated_picker,
            WallpaperSlot::Lock => &self.lock_picker,
        }
    }

    pub fn picker_mut(&mut self, slot: WallpaperSlot) -> &mut WallpaperPicker {
        match slot {
            WallpaperSlot::Still => &mut self.static_picker,
            WallpaperSlot::Animated => &mut self.animated_picker,
            WallpaperSlot::Lock => &mut self.lock_picker,
        }
    }
}
