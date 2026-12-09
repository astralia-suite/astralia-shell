//! The desktop widget surface of one output: a full-output `Bottom` layer surface that takes input
//! only over its cards. Each widget is a `Face` drawn inside a scaled, turned group; a tick each
//! second repaints the ones that change and refreshes what they read.

use std::cell::Cell;
use std::rc::Rc;

use smithay_client_toolkit::compositor::{CompositorState, Region};
use smithay_client_toolkit::shell::WaylandSurface;
use smithay_client_toolkit::shell::wlr_layer::{Anchor, KeyboardInteractivity, Layer, LayerShell};
use wayland_client::protocol::wl_output::WlOutput;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Proxy, QueueHandle};

use super::edit::{
    Badge, Drag, Edit, ShelfItem, badges, clamp_into, fits, free_spot, paint_over, paint_under,
    placement_area, shelf, snap,
};
use super::model::{bounds, group, to_local};
use super::view::Regions;
use super::{Face, widget_at};
use crate::base::input::{Button, KeyEvent, KeyKind};
use crate::base::wall_clock::until_next_second;
use crate::config::settings::{SCALE_MAX, SCALE_MIN, WidgetKind, WidgetSpec};
use crate::modules::bar::panel::content::PanelSources;
use crate::render::canvas::{Canvas, GroupOptions};
use crate::render::geometry::Rect;
use crate::service::runtime;
use crate::wayland::State;
use crate::wayland::render::egl::Egl;
use crate::wayland::render::gl_canvas::GlCanvas;
use crate::wayland::render::layer_window::LayerWindow;
use crate::wayland::render::renderer::Renderer;

pub const LAYER_NAMESPACE: &str = "astralia-shell-desktop";

/// The second tick's link back to its desktop: dropping the desktop ends the tick.
#[derive(Default)]
struct Ticker {
    /// Some widget changes by the second.
    wanted: Cell<bool>,
    /// A tick came since the last frame, so the faces refresh before painting.
    due: Cell<bool>,
}

/// Repaints once a second, on the second, while `ticker` lives and is wanted.
fn start_ticking(ticker: &Rc<Ticker>, notify: Rc<dyn Fn()>) {
    let weak = Rc::downgrade(ticker);
    runtime::spawn(async move {
        loop {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default();
            async_io::Timer::after(until_next_second(now.subsec_nanos())).await;
            let Some(ticker) = weak.upgrade() else { return };
            if ticker.wanted.get() {
                ticker.due.set(true);
                notify();
            }
        }
    });
}

struct Widget {
    /// Its spec's position in `Desktop.specs`, which also lists widgets whose service is missing.
    index: usize,
    spec: WidgetSpec,
    /// Added from the shelf and not yet placed: it gets a free spot once its size is known.
    placing: bool,
    face: Face,
    /// Its tappable areas as last painted, in its own coordinates.
    regions: Regions,
    /// What it paints untransformed, as last painted; zero before the first frame, which keeps it
    /// out of hits and the input region.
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
    ticker: Rc<Ticker>,
    /// The input region last sent; `None` before the first frame, when it is empty.
    input: Option<Vec<Rect>>,
    hand: bool,
    /// Present while edit mode is on.
    edit: Option<Edit>,
    /// The widget list changed in edit mode and is to be saved.
    dirty: bool,
    /// Edit mode asked to end (Done or Escape).
    exit: bool,
}

/// A widget for `spec`; `None` when the service it reads is missing.
fn build(index: usize, spec: &WidgetSpec, sources: &PanelSources) -> Option<Widget> {
    let Some(face) = Face::new(spec, sources) else {
        ::log::warn!("desktop: no service for a {} widget", spec.kind.name());
        return None;
    };
    Some(Widget {
        index,
        spec: spec.clone(),
        placing: false,
        face,
        regions: Regions::new(),
        size: (0.0, 0.0),
    })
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
    /// `notify` asks for a repaint: each second, when the track changes and when an image decodes.
    pub fn new(
        compositor: &CompositorState,
        layer_shell: &LayerShell,
        qh: &QueueHandle<State>,
        output: &WlOutput,
        specs: &[WidgetSpec],
        sources: PanelSources,
        notify: Rc<dyn Fn()>,
    ) -> Desktop {
        let surface = compositor.create_surface(qh);
        let layer = layer_shell.create_layer_surface(
            qh,
            surface,
            Layer::Bottom,
            Some(LAYER_NAMESPACE),
            Some(output),
        );
        layer.set_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
        layer.set_exclusive_zone(-1);
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        set_region(layer.wl_surface(), compositor, &[]);
        layer.commit();
        let mut canvas = GlCanvas::new();
        canvas.set_on_image_ready(notify.clone());
        let ticker = Rc::new(Ticker::default());
        start_ticking(&ticker, notify.clone());
        if let Some(media) = &sources.media {
            let (weak, notify) = (Rc::downgrade(&ticker), notify.clone());
            media.changed.connect(move |_| {
                if weak.upgrade().is_some() {
                    notify();
                }
            });
        }
        let mut desktop = Desktop {
            window: LayerWindow::new(layer, 1),
            canvas,
            specs: Vec::new(),
            widgets: Vec::new(),
            sources,
            notify,
            ticker,
            input: None,
            hand: false,
            edit: None,
            dirty: false,
            exit: false,
        };
        desktop.set_specs(specs);
        desktop
    }

    /// Ticks each second only while some widget changes by the second.
    fn sync_ticker(&self) {
        self.ticker
            .wanted
            .set(self.widgets.iter().any(|w| w.face.ticks()));
    }

    /// Rebuilds the widgets when the list changed.
    pub fn set_specs(&mut self, specs: &[WidgetSpec]) {
        if self.specs == specs {
            return;
        }
        self.specs = specs.to_vec();
        self.widgets = specs
            .iter()
            .enumerate()
            .filter_map(|(i, spec)| build(i, spec, &self.sources))
            .collect();
        self.sync_ticker();
        // Indexes into the old list mean nothing now.
        if let Some(edit) = &mut self.edit {
            (edit.selected, edit.drag) = (None, None);
        }
    }

    /// The widget list as edit mode left it, to save.
    pub fn specs(&self) -> &[WidgetSpec] {
        &self.specs
    }

    pub fn editing(&self) -> bool {
        self.edit.is_some()
    }

    /// Turns edit mode on or off. On, the surface rises above windows, takes the whole output's input
    /// and the keyboard on demand; off, it goes back under them with input over its cards only.
    pub fn set_editing(&mut self, on: bool) {
        if on == self.editing() {
            return;
        }
        let layer = &self.window.layer;
        if on {
            self.edit = Some(Edit::new());
            layer.set_layer(Layer::Top);
            layer.set_keyboard_interactivity(KeyboardInteractivity::OnDemand);
            layer.wl_surface().set_input_region(None);
        } else {
            self.edit = None;
            layer.set_layer(Layer::Bottom);
            layer.set_keyboard_interactivity(KeyboardInteractivity::None);
            // The next frame sends the cards' region again.
            self.input = None;
        }
        layer.commit();
        self.hand = false;
        (self.notify)();
    }

    /// True once after edit mode changed the widget list.
    pub fn take_dirty(&mut self) -> bool {
        std::mem::take(&mut self.dirty)
    }

    /// True once after Done or Escape.
    pub fn take_exit(&mut self) -> bool {
        std::mem::take(&mut self.exit)
    }

    fn output(&self) -> Rect {
        Rect {
            x: 0.0,
            y: 0.0,
            w: self.window.width as f32,
            h: self.window.height as f32,
        }
    }

    /// Replaces widget `i`'s spec, in the widget and in the list that is saved.
    fn set_spec(&mut self, i: usize, spec: WidgetSpec) {
        self.specs[self.widgets[i].index] = spec.clone();
        self.widgets[i].spec = spec;
    }

    fn remove(&mut self, i: usize) {
        let gone = self.widgets.remove(i).index;
        self.specs.remove(gone);
        for w in self.widgets.iter_mut().filter(|w| w.index > gone) {
            w.index -= 1;
        }
        if let Some(edit) = &mut self.edit {
            (edit.selected, edit.drag) = (None, None);
        }
        self.sync_ticker();
        self.dirty = true;
    }

    /// Adds a `kind` widget, off screen until its first frame tells its size and it is placed.
    fn add(&mut self, kind: WidgetKind) {
        let spec = WidgetSpec::at(kind, -1e5, -1e5);
        let Some(mut widget) = build(self.specs.len(), &spec, &self.sources) else {
            return;
        };
        widget.placing = true;
        self.specs.push(spec);
        self.widgets.push(widget);
        self.sync_ticker();
        if let Some(edit) = &mut self.edit {
            (edit.selected, edit.drag) = (Some(self.widgets.len() - 1), None);
        }
    }

    /// Gives every newly added widget whose size is now known the first free spot, clear of the
    /// shelf when there is room, else anywhere; one with no room at all is dropped. True when
    /// anything moved.
    fn place_new(&mut self) -> bool {
        let (output, area) = (self.output(), placement_area(self.output()));
        let mut moved = false;
        while let Some(i) = self
            .widgets
            .iter()
            .position(|w| w.placing && w.size.0 > 0.0)
        {
            self.widgets[i].placing = false;
            let boxes = self.cards();
            let b = boxes[i];
            match free_spot(&boxes, b.w, b.h, area).or_else(|| free_spot(&boxes, b.w, b.h, output))
            {
                Some((x, y)) => {
                    let spec = WidgetSpec {
                        x,
                        y,
                        ..self.widgets[i].spec.clone()
                    };
                    self.set_spec(i, spec);
                    self.dirty = true;
                }
                None => {
                    ::log::info!(
                        "desktop: no room for a {} widget",
                        self.widgets[i].spec.kind.name()
                    );
                    self.remove(i);
                }
            }
            moved = true;
        }
        moved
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

    /// Paints every widget and updates the input region; true when a size changed and another frame
    /// is due to paint it in place.
    pub fn draw(
        &mut self,
        egl: &Egl,
        renderer: &mut Renderer,
        compositor: &CompositorState,
    ) -> bool {
        if self.ticker.due.replace(false) {
            for w in &self.widgets {
                w.face.refresh();
            }
        }
        if !self.window.begin(egl, renderer) {
            return false;
        }
        let output = self.output();
        let mut resized = false;
        let mut frame = self.canvas.begin(renderer, self.window.scale);
        if let Some(edit) = &self.edit {
            paint_under(&mut frame, edit, output);
        }
        for w in &mut self.widgets {
            // The face paints at its group's top-left; the group scales and turns it into place.
            let g = group(&w.spec, w.size);
            frame.begin_group(
                g,
                GroupOptions {
                    scale: w.spec.scale,
                    rotation: w.spec.rotation as f32,
                    ..GroupOptions::default()
                },
            );
            w.regions.clear();
            let size = w.face.paint(&mut frame, &mut w.regions);
            frame.end_group();
            // A new size moves a scaled or turned widget's centre, so it is painted again in place.
            resized |= size != w.size;
            w.size = size;
        }
        if let Some(edit) = &self.edit {
            let boxes: Vec<Rect> = self.widgets.iter().map(Widget::bounds).collect();
            paint_over(&mut frame, edit, &boxes, output);
        }
        frame.flush();
        // Edit mode takes the whole output; otherwise input is only over the cards.
        let input: Vec<Rect> = self.cards().into_iter().filter(|c| c.w > 0.0).collect();
        if self.edit.is_none() && self.input.as_ref() != Some(&input) {
            set_region(self.window.layer.wl_surface(), compositor, &input);
            self.input = Some(input);
        }
        // Placed after the frame that measured it; it shows at its spot on the next one.
        resized |= self.place_new();
        self.window.end(egl);
        resized
    }

    /// The widget and its action under `(x, y)`, through the widget's scale and turn.
    fn action_at(&self, x: f64, y: f64) -> Option<(usize, super::view::Action)> {
        let i = widget_at(&self.cards(), x, y)?;
        let (lx, ly) = self.widgets[i].local(x, y);
        self.widgets[i]
            .regions
            .iter()
            .find(|(r, _)| r.contains(lx, ly))
            .map(|&(_, a)| (i, a))
    }

    /// The pointer over the surface (`Some`) or gone (`None`): the hand over a button.
    pub fn pointer(&mut self, at: Option<(f64, f64)>, shift: bool) {
        if self.edit.is_some() {
            self.edit_motion(at, shift);
            return;
        }
        self.hand = at.is_some_and(|(x, y)| self.action_at(x, y).is_some());
    }

    pub fn press(&mut self, x: f64, y: f64, button: Button) {
        if self.edit.is_some() {
            if button == Button::Left {
                self.edit_press(x, y);
            }
            return;
        }
        if button != Button::Left {
            return;
        }
        if let Some((i, action)) = self.action_at(x, y) {
            self.widgets[i].face.activate(action);
            (self.notify)();
        }
    }

    pub fn release(&mut self) {
        let Some(edit) = &mut self.edit else { return };
        // A finished move or resize is saved once, not on every step.
        let Some(drag) = edit.drag.take() else { return };
        let blocked = std::mem::take(&mut edit.blocked);
        // Dropped on another widget: back to where the drag began.
        if let (Drag::Move { from: (x, y), .. }, true, Some(i)) = (drag, blocked, edit.selected) {
            let spec = WidgetSpec {
                x,
                y,
                ..self.widgets[i].spec.clone()
            };
            self.set_spec(i, spec);
        }
        self.dirty = true;
        (self.notify)();
    }

    pub fn wants_hand(&self) -> bool {
        self.hand
    }

    /// A key in edit mode: `Escape` ends it, `Delete`/`Backspace` removes the selection, `G` flips the
    /// grid. False when not editing or the key means nothing here.
    pub fn key(&mut self, event: &KeyEvent) -> bool {
        let Some(edit) = &mut self.edit else {
            return false;
        };
        match event.kind {
            KeyKind::Escape => self.exit = true,
            KeyKind::Delete | KeyKind::Backspace => {
                if let Some(i) = edit.selected {
                    self.remove(i);
                }
            }
            KeyKind::Text if event.text.eq_ignore_ascii_case("g") => edit.grid = !edit.grid,
            _ => return false,
        }
        (self.notify)();
        true
    }

    /// Whatever in edit mode is under `(x, y)` reacts to a press.
    fn edit_target(&self, x: f64, y: f64) -> bool {
        let boxes = self.cards();
        let output = self.output();
        let on_badge = self
            .edit
            .as_ref()
            .and_then(|e| e.selected)
            .and_then(|i| boxes.get(i))
            .is_some_and(|b| badges(*b, output).iter().any(|(r, _)| r.contains(x, y)));
        on_badge
            || shelf(self.output()).1.iter().any(|(r, _)| r.contains(x, y))
            || widget_at(&boxes, x, y).is_some()
    }

    fn edit_press(&mut self, x: f64, y: f64) {
        let output = self.output();
        let boxes = self.cards();
        // Badges first: they are drawn over the shelf.
        let selected = self
            .edit
            .as_ref()
            .and_then(|e| e.selected)
            .filter(|&i| boxes.get(i).is_some_and(|b| b.w > 0.0));
        if let Some(i) = selected
            && let Some(&(_, badge)) = badges(boxes[i], output)
                .iter()
                .find(|(r, _)| r.contains(x, y))
        {
            match badge {
                Badge::Remove => self.remove(i),
                Badge::Turn => {
                    let w = &self.widgets[i];
                    let spec = WidgetSpec {
                        rotation: (w.spec.rotation + 90) % 360,
                        ..w.spec.clone()
                    };
                    // A turn that would overlap or leave the output is refused.
                    if fits(&boxes, Some(i), bounds(&spec, w.size), output) {
                        self.set_spec(i, spec);
                        self.dirty = true;
                    }
                }
                Badge::Resize => {
                    let scale = self.widgets[i].spec.scale;
                    if let Some(edit) = &mut self.edit {
                        edit.drag = Some(Drag::Resize {
                            scale,
                            from: boxes[i],
                        });
                    }
                }
            }
            (self.notify)();
            return;
        }
        if let Some(&(_, item)) = shelf(output).1.iter().find(|(r, _)| r.contains(x, y)) {
            match item {
                ShelfItem::Done => self.exit = true,
                ShelfItem::Add(kind) => self.add(kind),
            }
            (self.notify)();
            return;
        }
        let hit = widget_at(&boxes, x, y);
        if let Some(edit) = &mut self.edit {
            edit.selected = hit;
            edit.blocked = false;
            edit.drag = hit.map(|i| Drag::Move {
                dx: x as f32 - boxes[i].x,
                dy: y as f32 - boxes[i].y,
                from: (boxes[i].x, boxes[i].y),
            });
        }
        (self.notify)();
    }

    /// Pointer motion in edit mode. A moved widget follows the pointer anywhere on the output, even
    /// over other widgets (then marked blocked); a resize may always shrink, but grows only while it
    /// fits. The shelf hides during both, so the space under it is usable.
    fn edit_motion(&mut self, at: Option<(f64, f64)>, shift: bool) {
        let hand = at.is_some_and(|(x, y)| self.edit_target(x, y));
        let Some(edit) = &mut self.edit else { return };
        let hover_moved = edit.pointer != at;
        edit.pointer = at;
        let (grid, drag, selected) = (edit.grid, edit.drag, edit.selected);
        self.hand = hand || drag.is_some();
        let (Some((x, y)), Some(drag), Some(i)) = (at, drag, selected) else {
            if hover_moved {
                (self.notify)();
            }
            return;
        };
        let (output, boxes) = (self.output(), self.cards());
        let b = boxes[i];
        let w = &self.widgets[i];
        let next = match drag {
            Drag::Move { dx, dy, .. } => {
                let (tx, ty) = (x as f32 - dx, y as f32 - dy);
                // Shift holds snapping off.
                let (tx, ty) = if shift {
                    (tx, ty)
                } else {
                    snap(tx, ty, (b.w, b.h), &boxes, Some(i), output, grid)
                };
                let (tx, ty) = clamp_into(tx, ty, (b.w, b.h), output);
                Some(WidgetSpec {
                    x: tx,
                    y: ty,
                    ..w.spec.clone()
                })
            }
            Drag::Resize { scale, from } => {
                let ratio = ((x as f32 - from.x) / from.w).max((y as f32 - from.y) / from.h);
                let scale = ((scale * ratio / 0.05).round() * 0.05).clamp(SCALE_MIN, SCALE_MAX);
                let spec = WidgetSpec {
                    scale,
                    ..w.spec.clone()
                };
                (scale < w.spec.scale || fits(&boxes, Some(i), bounds(&spec, w.size), output))
                    .then_some(spec)
            }
        };
        if let Some(spec) = next.filter(|s| *s != w.spec) {
            self.set_spec(i, spec);
        }
        if let Drag::Move { .. } = drag {
            let blocked = !fits(&self.cards(), Some(i), self.widgets[i].bounds(), output);
            if let Some(edit) = &mut self.edit {
                edit.blocked = blocked;
            }
        }
        (self.notify)();
    }

    pub fn destroy(self, egl: &Egl, renderer: &Renderer) {
        if egl.make_current(None) {
            self.canvas.destroy(renderer);
        }
        self.window.destroy(egl);
    }
}
