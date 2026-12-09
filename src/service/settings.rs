use std::cell::{Ref, RefCell};
use std::io;
use std::os::fd::OwnedFd;
use std::path::Path;
use std::rc::{Rc, Weak};

use async_io::Async;

use crate::base::inotify;
use crate::base::signal::Signal;
use crate::config::file::read_text_file;
use crate::config::settings::{
    Config, ConfigFiles, LEGACY_FILE, parse_config, parse_files, serialize_files,
};
use crate::service::runtime;

/// The config, kept in `settings.json`, `wallpapers.json` and `widgets.json` in one directory.
pub struct SettingsService {
    dir: String,
    config: RefCell<Config>,
    pub changed: Signal,
}

/// Splits the old single `config.json` into the three files once, keeping it as `config.json.migrated`.
fn migrate(dir: &str) {
    let legacy = format!("{dir}/{LEGACY_FILE}");
    if ConfigFiles::read(dir).any() {
        return;
    }
    let Some(text) = read_text_file(&legacy) else {
        return;
    };
    if !serialize_files(&parse_config(&text)).write_changed(dir, &ConfigFiles::default()) {
        ::log::error!("settings: could not split {legacy}, left as is");
        return;
    }
    match std::fs::rename(&legacy, format!("{legacy}.migrated")) {
        Ok(()) => ::log::info!(
            "settings: split {legacy} into {}",
            ConfigFiles::NAMES.join(", ")
        ),
        Err(e) => ::log::error!("settings: split {legacy} but could not rename it: {e}"),
    }
}

impl SettingsService {
    /// Loads the files in `dir` and reloads whenever one is written, renamed over or removed.
    pub fn start_with(dir: String) -> Rc<SettingsService> {
        migrate(&dir);
        let config = parse_files(&ConfigFiles::read(&dir));
        let service = Rc::new(SettingsService {
            dir,
            config: RefCell::new(config),
            changed: Signal::default(),
        });
        match watch(Path::new(&service.dir)) {
            Ok(fd) => runtime::spawn(watch_loop(fd, Rc::downgrade(&service))),
            Err(e) => ::log::error!("settings: cannot watch {}: {e}", service.dir),
        }
        service
    }

    pub fn config(&self) -> Ref<'_, Config> {
        self.config.borrow()
    }

    /// Applies `edit` to the config as it is on disk now (a change not yet seen by the watch is kept),
    /// writes only the files whose text changed and fires `changed` once. The watch's reload of our
    /// own write finds no difference and fires nothing.
    pub fn update(&self, edit: impl FnOnce(&mut Config)) {
        let disk = ConfigFiles::read(&self.dir);
        let base = parse_files(&disk);
        let mut next = base.clone();
        edit(&mut next);
        if next != base && !serialize_files(&next).write_changed(&self.dir, &disk) {
            return;
        }
        if next == *self.config.borrow() {
            return;
        }
        *self.config.borrow_mut() = next;
        self.changed.emit(&());
    }

    fn reload(&self) {
        let files = ConfigFiles::read(&self.dir);
        if !files.any() {
            ::log::info!("settings: config removed, using defaults");
        }
        let next = parse_files(&files);
        if next == *self.config.borrow() {
            return;
        }
        ::log::info!("settings: reloaded {}", self.dir);
        *self.config.borrow_mut() = next;
        self.changed.emit(&());
    }
}

/// Where a module reads the config and sends its edits.
pub trait ConfigStore {
    fn config(&self) -> Ref<'_, Config>;
    fn update(&self, edit: &mut dyn FnMut(&mut Config));
}

impl ConfigStore for SettingsService {
    fn config(&self) -> Ref<'_, Config> {
        SettingsService::config(self)
    }

    fn update(&self, edit: &mut dyn FnMut(&mut Config)) {
        SettingsService::update(self, |c| edit(c));
    }
}

/// Watches the directory, since editors save by rename and a watch on a file is lost then.
fn watch(dir: &Path) -> io::Result<Async<OwnedFd>> {
    let _ = std::fs::create_dir_all(dir);
    let fd = inotify::open()?;
    inotify::add_watch(
        &fd,
        dir,
        libc::IN_CLOSE_WRITE | libc::IN_MOVED_TO | libc::IN_MOVED_FROM | libc::IN_DELETE,
    )?;
    Ok(fd)
}

async fn watch_loop(fd: Async<OwnedFd>, service: Weak<SettingsService>) {
    while fd.readable().await.is_ok() {
        let names = inotify::drain(&fd);
        if !names
            .iter()
            .any(|n| ConfigFiles::NAMES.iter().any(|f| n == f.as_bytes()))
        {
            continue;
        }
        let Some(service) = service.upgrade() else {
            return;
        };
        service.reload();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::settings::{BarStyle, RainMode, WidgetKind};
    use crate::service::runtime;
    use calloop::EventLoop;
    use std::cell::Cell;
    use std::time::{Duration, Instant};

    fn pump_until(event_loop: &mut EventLoop<'static, ()>, done: impl Fn() -> bool) -> bool {
        let deadline = Instant::now() + Duration::from_secs(2);
        while !done() && Instant::now() < deadline {
            event_loop
                .dispatch(Duration::from_millis(20), &mut ())
                .unwrap();
        }
        done()
    }

    fn start_in(
        dir: &tempfile::TempDir,
    ) -> (
        EventLoop<'static, ()>,
        String,
        Rc<SettingsService>,
        Rc<Cell<i32>>,
    ) {
        let path = dir.path().join("astralia").to_str().unwrap().to_string();
        let event_loop: EventLoop<'static, ()> = EventLoop::try_new().unwrap();
        runtime::attach(&event_loop.handle()).unwrap();
        let service = SettingsService::start_with(path.clone());
        let emitted = Rc::new(Cell::new(0));
        let e = emitted.clone();
        service.changed.connect(move |_| e.set(e.get() + 1));
        (event_loop, path, service, emitted)
    }

    #[test]
    fn settings_reload_on_rename() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("astralia");
        std::fs::create_dir_all(&root).unwrap();
        let settings = root.join("settings.json");
        std::fs::write(&settings, r#"{"bar": {"autohideEnabled": true}}"#).unwrap();
        let (mut event_loop, _, service, emitted) = start_in(&dir);
        assert!(service.config().autohide);

        // An unrelated file in the directory is ignored.
        std::fs::write(root.join("other.json"), "{}").unwrap();
        let fresh = root.join("settings.json.new");
        std::fs::write(&fresh, r#"{"bar": {"autohideEnabled": false}}"#).unwrap();
        std::fs::rename(&fresh, &settings).unwrap();
        assert!(
            pump_until(&mut event_loop, || emitted.get() == 1),
            "a rename over the file is reloaded"
        );
        assert!(!service.config().autohide);

        // Rewriting the same content is no change.
        std::fs::write(&settings, r#"{"bar": {"autohideEnabled": false}}"#).unwrap();
        event_loop
            .dispatch(Duration::from_millis(100), &mut ())
            .unwrap();
        assert_eq!(emitted.get(), 1, "an identical reload emits nothing");

        std::fs::write(
            root.join("widgets.json"),
            r#"{"DP-1": [{"kind": "clock", "x": 1, "y": 2}]}"#,
        )
        .unwrap();
        assert!(
            pump_until(&mut event_loop, || emitted.get() == 2),
            "widgets.json alone is reloaded"
        );
        assert_eq!(
            service.config().desktop_widgets["DP-1"][0].kind,
            WidgetKind::Clock
        );

        std::fs::write(root.join("wallpapers.json"), r#"{"dir": "/walls"}"#).unwrap();
        assert!(
            pump_until(&mut event_loop, || emitted.get() == 3),
            "and so is wallpapers.json"
        );
        assert_eq!(service.config().wallpaper_dir, "/walls");

        for name in ConfigFiles::NAMES {
            std::fs::remove_file(root.join(name)).unwrap();
        }
        assert!(
            pump_until(&mut event_loop, || *service.config() == Config::default()),
            "removing every file reverts to the defaults"
        );
    }

    #[test]
    fn settings_service_writes() {
        let dir = tempfile::tempdir().unwrap();
        let (mut event_loop, root, service, emitted) = start_in(&dir);
        let file = |name: &str| format!("{root}/{name}");
        assert!(
            !ConfigFiles::read(&root).any(),
            "a missing config is not written"
        );
        assert_eq!(
            *service.config(),
            Config::default(),
            "a missing config yields the defaults"
        );

        service.update(|cfg| cfg.autohide = true);
        assert!(
            emitted.get() == 1 && service.config().autohide,
            "update stores and emits"
        );
        assert!(
            ConfigFiles::NAMES
                .iter()
                .all(|n| Path::new(&file(n)).exists()),
            "the first write creates all three files"
        );
        service.update(|cfg| cfg.autohide = true);
        assert_eq!(emitted.get(), 1, "an unchanged update emits nothing");
        event_loop
            .dispatch(Duration::from_millis(50), &mut ())
            .unwrap();
        assert_eq!(
            emitted.get(),
            1,
            "the service's own write is not reloaded as a change"
        );

        let before = ConfigFiles::read(&root);
        let mtime = |n: &str| std::fs::metadata(file(n)).unwrap().modified().unwrap();
        let (settings_at, wallpapers_at) = (mtime("settings.json"), mtime("wallpapers.json"));
        std::thread::sleep(Duration::from_millis(20));
        let spec = crate::config::settings::WidgetSpec::at(WidgetKind::Media, 5.0, 6.0);
        service.update(|cfg| {
            _ = cfg
                .desktop_widgets
                .insert("DP-1".into(), vec![spec.clone()])
        });
        let after = ConfigFiles::read(&root);
        assert!(
            after.settings == before.settings
                && after.wallpapers == before.wallpapers
                && after.widgets != before.widgets,
            "a widget edit only changes widgets.json"
        );
        assert!(
            mtime("settings.json") == settings_at && mtime("wallpapers.json") == wallpapers_at,
            "and leaves the other files unwritten"
        );

        let mut external = service.config().clone();
        external.rain.mode = RainMode::Stiletto;
        std::fs::write(
            file("settings.json"),
            serialize_files(&external).settings.unwrap(),
        )
        .unwrap();
        assert!(
            pump_until(&mut event_loop, || service.config().rain.mode
                == RainMode::Stiletto),
            "an external edit is reloaded"
        );
    }

    #[test]
    fn config_watch_in_place_write() {
        let dir = tempfile::tempdir().unwrap();
        let (mut event_loop, root, service, emitted) = start_in(&dir);
        let path = format!("{root}/settings.json");
        std::fs::write(&path, r#"{"bar":{"autohideEnabled":true}}"#).unwrap();
        assert!(pump_until(&mut event_loop, || emitted.get() == 1));
        std::fs::write(&path, r#"{"bar":{"autohideEnabled":true,"style":"pop"}}"#).unwrap();
        assert!(
            pump_until(&mut event_loop, || emitted.get() == 2),
            "an in-place write is seen"
        );
        assert_eq!(service.config().bar_style, BarStyle::Pop);
    }

    #[test]
    fn settings_update_rereads() {
        let dir = tempfile::tempdir().unwrap();
        let (mut event_loop, root, service, emitted) = start_in(&dir);
        service.update(|cfg| cfg.autohide = true);
        assert_eq!(emitted.get(), 1);

        // Changed on disk, and the watch has not run yet.
        let mut disk = service.config().clone();
        disk.bar_style = BarStyle::Pop;
        std::fs::write(
            format!("{root}/settings.json"),
            serialize_files(&disk).settings.unwrap(),
        )
        .unwrap();
        service.update(|cfg| cfg.default_osd = false);
        assert_eq!(emitted.get(), 2, "one change for the edit");
        let cfg = service.config().clone();
        assert!(
            cfg.bar_style == BarStyle::Pop && !cfg.default_osd && cfg.autohide,
            "the disk change is kept and the edit added"
        );
        assert_eq!(
            parse_files(&ConfigFiles::read(&root)),
            cfg,
            "the files hold both"
        );

        event_loop
            .dispatch(Duration::from_millis(100), &mut ())
            .unwrap();
        assert_eq!(
            emitted.get(),
            2,
            "the reloads that follow do not fire again"
        );
    }

    #[test]
    fn legacy_config_is_split_once() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("astralia");
        std::fs::create_dir_all(&root).unwrap();
        let legacy = r#"{"bar": {"style": "pop"}, "wallpaper": {"dir": "/walls"}, "desktop": {"widgets": {"DP-1": [{"kind": "clock", "x": 3, "y": 4}]}}}"#;
        std::fs::write(root.join("config.json"), legacy).unwrap();
        let (_event_loop, path, service, _) = start_in(&dir);
        let cfg = service.config().clone();
        assert!(
            cfg.bar_style == BarStyle::Pop
                && cfg.wallpaper_dir == "/walls"
                && cfg.desktop_widgets["DP-1"].len() == 1,
            "nothing is lost"
        );
        let files = ConfigFiles::read(&path);
        assert!(
            files
                .settings
                .as_deref()
                .is_some_and(|t| t.contains("\"pop\"")
                    && !t.contains("/walls")
                    && !t.contains("clock")),
            "settings.json holds only settings"
        );
        assert!(
            files
                .wallpapers
                .as_deref()
                .is_some_and(|t| t.contains("/walls") && !t.contains("\"wallpaper\"")),
            "wallpapers.json is the bare section"
        );
        assert!(
            files
                .widgets
                .as_deref()
                .is_some_and(|t| t.contains("\"DP-1\"") && t.contains("clock")),
            "widgets.json is the bare map"
        );
        assert!(
            !root.join("config.json").exists() && root.join("config.json.migrated").exists(),
            "the old file is kept as .migrated"
        );

        // A config.json appearing next to split files is left alone.
        std::fs::write(root.join("config.json"), r#"{"bar": {"style": "okinami"}}"#).unwrap();
        migrate(&path);
        assert!(
            root.join("config.json").exists()
                && parse_files(&ConfigFiles::read(&path)).bar_style == BarStyle::Pop
        );
    }
}
