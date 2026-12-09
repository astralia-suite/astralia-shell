//! The desktop widget surface of one output: a full-output `Bottom` layer surface that takes input
//! only over its cards. Each widget is a bar `Panel` kept open, so it looks, animates and reacts as
//! the panel does; every change it reports goes through `notify`.

use std::rc::Rc;

use smithay_client_toolkit::compositor::{CompositorState, Region};
use smithay_client_toolkit::shell::WaylandSurface;
use smithay_client_toolkit::shell::wlr_layer::{Anchor, KeyboardInteractivity, Layer, LayerShell};
use wayland_client::protocol::wl_output::WlOutput;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Proxy, QueueHandle};

use super::model::{bounds, group, to_local};
use super::{StickerContent, widget_at};
use crate::base::input::Button;
use crate::config::settings::{WidgetKind, WidgetSpec};
use crate::modules::bar::panel::content::PanelSources;
use crate::modules::bar::panel::content::date_panel::DatePanel;
use crate::modules::bar::panel::content::media_panel::MediaPanel;
use crate::modules::bar::panel::content::resource_panel::ResourcePanel;
use crate::modules::bar::panel::content::time_panel::TimePanel;
use crate::modules::bar::panel::core::panel::{Panel, PanelContent};
use crate::render::canvas::{Canvas, GroupOptions};
use crate::render::geometry::Rect;
use crate::wayland::State;
use crate::wayland::render::egl::Egl;
use crate::wayland::render::gl_canvas::GlCanvas;
use crate::wayland::render::layer_window::LayerWindow;
use crate::wayland::render::renderer::Renderer;

pub const LAYER_NAMESPACE: &str = "astralia-shell-desktop";

/// What a widget shows; `None` when the service it reads is missing.
fn content(spec: &WidgetSpec, sources: &PanelSources) -> Option<Box<dyn PanelContent>> {
    Some(match spec.kind {
        WidgetKind::Clock => Box::new(TimePanel::default()),
        WidgetKind::Calendar => Box::new(DatePanel::default()),
        WidgetKind::Media => Box::new(MediaPanel::new(sources.media.clone()?)),
        WidgetKind::Sysmon => Box::new(ResourcePanel::new(sources.telemetry.clone()?)),
        WidgetKind::Sticker => Box::new(StickerContent::new(spec)),
    })
}

struct Widget {
    spec: WidgetSpec,
    panel: Panel,
    /// What the panel paints untransformed (card and rollers), as last painted; zero before the
    /// first frame and once the panel was closed, which keeps it out of hits and the input region.
    size: (f32, f32),
}

impl Widget {
    fn bounds(&self) -> Rect {
        bounds(&self.spec, self.size)
    }

    fn local(&self, x: f64, y: f64) -> (f64, f64) {
        to_local(&self.spec, self.size, x, y)
    }
}

pub struct Desktop {
    pub window: LayerWindow,
    canvas: GlCanvas,
    specs: Vec<WidgetSpec>,
    widgets: Vec<Widget>,
    sources: PanelSources,
    notify: Rc<dyn Fn()>,
    /// The input region last sent; `None` before the first frame, when it is empty.
    input: Option<Vec<Rect>>,
    /// The widget a press landed on, which gets the drag and the release.
    held: Option<usize>,
    hand: bool,
}

fn set_region(surface: &WlSurface, compositor: &CompositorState, cards: &[Rect]) {
    match Region::new(compositor) {
        Ok(region) => {
            for r in cards {
                region.add(r.x as i32, r.y as i32, r.w.ceil() as i32, r.h.ceil() as i32);
            }
            surface.set_input_region(Some(region.wl_region()));
        }
        Err(e) => ::log::error!("desktop: no input region: {e}"),
    }
}

impl Desktop {
    /// `notify` asks for a repaint; panels call it when what they show changed.
    pub fn new(compositor: &CompositorState, layer_shell: &LayerShell, qh: &QueueHandle<State>, output: &WlOutput, specs: &[WidgetSpec], sources: PanelSources, notify: Rc<dyn Fn()>) -> Desktop {
        let surface = compositor.create_surface(qh);
        let layer = layer_shell.create_layer_surface(qh, surface, Layer::Bottom, Some(LAYER_NAMESPACE), Some(output));
        layer.set_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
        layer.set_exclusive_zone(-1);
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        set_region(layer.wl_surface(), compositor, &[]);
        layer.commit();
        let mut canvas = GlCanvas::new();
        canvas.set_on_image_ready(notify.clone());
        let mut desktop = Desktop { window: LayerWindow::new(layer, 1), canvas, specs: Vec::new(), widgets: Vec::new(), sources, notify, input: None, held: None, hand: false };
        desktop.set_specs(specs);
        desktop
    }

    /// Rebuilds the widgets when the list changed; a closed widget comes back with it.
    pub fn set_specs(&mut self, specs: &[WidgetSpec]) {
        if self.specs == specs {
            return;
        }
        self.specs = specs.to_vec();
        self.held = None;
        self.widgets = specs
            .iter()
            .filter_map(|spec| {
                let Some(content) = content(spec, &self.sources) else {
                    ::log::warn!("desktop: no service for a {} widget", spec.kind.name());
                    return None;
                };
                let mut panel = Panel::new(content);
                panel.on_changed.set(self.notify.clone());
                panel.open();
                Some(Widget { spec: spec.clone(), panel, size: (0.0, 0.0) })
            })
            .collect();
    }

    pub fn owns(&self, surface: &WlSurface) -> bool {
        self.window.owns(surface)
    }

    pub fn surface_id(&self) -> wayland_client::backend::ObjectId {
        self.window.layer.wl_surface().id()
    }

    pub fn configure(&mut self, egl: &Egl, width: i32, height: i32) {
        self.window.set_height(height);
        self.window.configure(egl, width);
    }

    fn cards(&self) -> Vec<Rect> {
        self.widgets.iter().map(Widget::bounds).collect()
    }

    /// Paints every widget and updates the input region; true while anything animates.
    pub fn draw(&mut self, egl: &Egl, renderer: &mut Renderer, compositor: &CompositorState) -> bool {
        let now = self.window.frame_time();
        for w in &mut self.widgets {
            w.panel.tick(now);
        }
        if !self.window.begin(egl, renderer) {
            return false;
        }
        let inset = Panel::inset();
        let mut resized = false;
        let mut frame = self.canvas.begin(renderer, self.window.scale);
        for w in &mut self.widgets {
            // The panel paints in its own box with its upper roller at the top; the group scales and turns it into place.
            let g = group(&w.spec, w.size);
            frame.begin_group(g, GroupOptions { scale: w.spec.scale, rotation: w.spec.rotation as f32, ..GroupOptions::default() });
            let card = w.panel.paint_at(&mut frame, inset.x, 0.0, g.w);
            frame.end_group();
            let size = if card.w > 0.0 { (card.w + 2.0 * inset.x, card.h + 2.0 * inset.y) } else { (0.0, 0.0) };
            // A new size moves a scaled or turned widget's centre, so it is painted again in place.
            resized |= size != w.size;
            w.size = size;
        }
        frame.flush();
        let input: Vec<Rect> = self.cards().into_iter().filter(|c| c.w > 0.0).collect();
        if self.input.as_ref() != Some(&input) {
            set_region(self.window.layer.wl_surface(), compositor, &input);
            self.input = Some(input);
        }
        self.window.end(egl);
        resized || self.widgets.iter().any(|w| w.panel.animating())
    }

    /// The pointer over the surface (`Some`) or gone (`None`): drags the held widget, hovers the
    /// rest, each in its own coordinates.
    pub fn pointer(&mut self, at: Option<(f64, f64)>) {
        const AWAY: (f64, f64) = (-1e9, -1e9);
        if let Some((x, y)) = at
            && let Some(w) = self.held.and_then(|i| self.widgets.get_mut(i))
        {
            let (lx, ly) = w.local(x, y);
            w.panel.move_to(lx, ly);
        }
        for w in &mut self.widgets {
            let (lx, ly) = at.map_or(AWAY, |(x, y)| w.local(x, y));
            w.panel.hover(lx, ly);
        }
        let under = at.and_then(|(x, y)| widget_at(&self.cards(), x, y).map(|i| (i, self.widgets[i].local(x, y))));
        self.hand = under.is_some_and(|(i, (lx, ly))| self.widgets[i].panel.clickable(lx, ly));
    }

    pub fn press(&mut self, x: f64, y: f64, button: Button) {
        let Some(i) = widget_at(&self.cards(), x, y) else { return };
        let (lx, ly) = self.widgets[i].local(x, y);
        self.widgets[i].panel.press(lx, ly, button);
        self.held = Some(i);
    }

    pub fn release(&mut self) {
        if let Some(w) = self.held.take().and_then(|i| self.widgets.get_mut(i)) {
            w.panel.release();
        }
    }

    pub fn wheel(&mut self, x: f64, y: f64, dy: f64) {
        if let Some(i) = widget_at(&self.cards(), x, y) {
            let (lx, ly) = self.widgets[i].local(x, y);
            self.widgets[i].panel.wheel(lx, ly, dy);
        }
    }

    pub fn wants_hand(&self) -> bool {
        self.hand
    }

    pub fn destroy(self, egl: &Egl, renderer: &Renderer) {
        if egl.make_current(None) {
            self.canvas.destroy(renderer);
        }
        self.window.destroy(egl);
    }
}
