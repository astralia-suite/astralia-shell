//! Desktop widgets: the shell's sticker look with see-through faces, at fixed spots on an output,
//! under its windows. Each one is a `Face` that draws itself with `view` and reads its own service.

pub mod edit;
pub mod model;
pub mod view;
pub mod wayland;

use std::cell::RefCell;
use std::rc::Rc;

use crate::base::wall_clock::now_tm;
use crate::config::settings::{WidgetKind, WidgetSpec};
use crate::modules::bar::panel::content::PanelSources;
use crate::render::canvas::Canvas;
use crate::render::geometry::Rect;
use crate::render::theme::palette;
use crate::service::media::{MediaPlayback, MediaService, media_is_local_art};
use crate::service::telemetry::Telemetry;
use view::{Action, Gauge, MediaView, Regions};

/// The topmost card under `(x, y)`; later cards paint over earlier ones.
pub fn widget_at(cards: &[Rect], x: f64, y: f64) -> Option<usize> {
    cards.iter().rposition(|c| c.w > 0.0 && c.contains(x, y))
}

/// What one widget shows, with the service it reads.
pub enum Face {
    Clock,
    Calendar,
    Media(Rc<MediaService>),
    Sysmon(Rc<RefCell<Telemetry>>),
    Sticker { path: String, w: f32, h: f32 },
}

impl Face {
    /// `None` when the service the kind reads is missing.
    pub fn new(spec: &WidgetSpec, sources: &PanelSources) -> Option<Face> {
        Some(match spec.kind {
            WidgetKind::Clock => Face::Clock,
            WidgetKind::Calendar => Face::Calendar,
            WidgetKind::Media => Face::Media(sources.media.clone()?),
            WidgetKind::Sysmon => Face::Sysmon(sources.telemetry.clone()?),
            WidgetKind::Sticker => Face::Sticker {
                path: spec.path.clone(),
                w: spec.w,
                h: spec.h,
            },
        })
    }

    /// Whether it shows something that changes by the second.
    pub fn ticks(&self) -> bool {
        !matches!(self, Face::Calendar | Face::Sticker { .. })
    }

    /// Fetches what changed since the last tick: the track position, the system stats.
    pub fn refresh(&self) {
        match self {
            Face::Media(media) => media.poll_position(),
            Face::Sysmon(telemetry) => telemetry.borrow_mut().poll(),
            _ => {}
        }
    }

    /// Draws at the origin, records tappable regions and returns the size.
    pub fn paint(&self, canvas: &mut dyn Canvas, regions: &mut Regions) -> (f32, f32) {
        match self {
            Face::Clock => view::clock(canvas, &now_tm()),
            Face::Calendar => {
                let tm = now_tm();
                view::calendar(canvas, tm.tm_year + 1900, tm.tm_mon, tm.tm_mday)
            }
            Face::Media(media) => {
                let status = media.status().clone();
                let t = &status.track;
                let cover = t
                    .art_url
                    .strip_prefix("file://")
                    .filter(|_| status.has_player && media_is_local_art(&t.art_url));
                let progress = if t.length_us > 0 {
                    (t.position_us as f32 / t.length_us as f32).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let title = match (status.has_player, t.title.is_empty()) {
                    (false, _) => "No player",
                    (true, true) => "Unknown",
                    (true, false) => t.title.as_str(),
                };
                let artist = if status.has_player {
                    t.artist.as_str()
                } else {
                    ""
                };
                let m = MediaView {
                    title,
                    artist,
                    cover,
                    playing: status.playback == MediaPlayback::Playing,
                    progress,
                };
                view::media(canvas, &m, regions)
            }
            Face::Sysmon(telemetry) => {
                let p = palette();
                let t = telemetry.borrow();
                let s = &t.stats;
                let gpu = if t.gpu.usage_percent < 0.0 {
                    -1.0
                } else {
                    t.gpu.usage_percent / 100.0
                };
                let disk = if s.disk_pct < 0.0 {
                    -1.0
                } else {
                    s.disk_pct / 100.0
                };
                let gauges = [
                    Gauge {
                        label: "cpu",
                        value: s.cpu_usage,
                        color: p.pop_a,
                    },
                    Gauge {
                        label: "gpu",
                        value: gpu,
                        color: p.accent,
                    },
                    Gauge {
                        label: "ram",
                        value: s.mem_usage,
                        color: p.pop_b,
                    },
                    Gauge {
                        label: "disk",
                        value: disk,
                        color: p.pop_c,
                    },
                ];
                view::sysmon(canvas, &gauges)
            }
            Face::Sticker { path, w, h } => view::sticker_photo(canvas, path, *w, *h),
        }
    }

    pub fn activate(&self, action: Action) {
        let Face::Media(media) = self else { return };
        match action {
            Action::Previous => media.previous(),
            Action::PlayPause => media.play_pause(),
            Action::Next => media.next(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widget_hit() {
        let a = Rect {
            x: 0.0,
            y: 0.0,
            w: 100.0,
            h: 100.0,
        };
        let b = Rect {
            x: 50.0,
            y: 50.0,
            w: 100.0,
            h: 100.0,
        };
        let cards = [a, b, Rect::default()];
        assert_eq!(widget_at(&cards, 10.0, 10.0), Some(0));
        assert_eq!(
            widget_at(&cards, 60.0, 60.0),
            Some(1),
            "the later card is on top"
        );
        assert_eq!(widget_at(&cards, 140.0, 140.0), Some(1));
        assert_eq!(widget_at(&cards, 0.0, 0.0), Some(0));
        assert_eq!(widget_at(&cards, 300.0, 5.0), None);
        assert_eq!(
            widget_at(&[Rect::default()], 0.0, 0.0),
            None,
            "a closed widget's empty card is never hit"
        );
    }
}
