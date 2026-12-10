//! Seat input: keysym translation, pointer tracking and the cursor shape.

use smithay_client_toolkit::reexports::protocols::wp::cursor_shape::v1::client::wp_cursor_shape_device_v1::{
    Shape, WpCursorShapeDeviceV1,
};
use smithay_client_toolkit::seat::keyboard::{Keysym, Modifiers};
use smithay_client_toolkit::seat::pointer::{BTN_LEFT, BTN_MIDDLE, BTN_RIGHT, PointerEvent, PointerEventKind};
use wayland_client::Proxy;
use wayland_client::backend::ObjectId;
use wayland_client::protocol::wl_surface::WlSurface;

use crate::base::input::{Button, KeyEvent, KeyKind};

/// The keysym without shift: a letter's lowercase form, anything else as is.
fn base_sym(keysym: Keysym) -> u32 {
    keysym
        .key_char()
        .and_then(|c| c.to_lowercase().next())
        .map(Keysym::from_char)
        .filter(|k| *k != Keysym::NoSymbol)
        .unwrap_or(keysym)
        .raw()
}

/// A key press as the UI sees it; `utf8` is the composed text, `None` for modifiers and dead keys mid-compose.
pub fn translate_key(keysym: Keysym, utf8: Option<&str>, mods: Modifiers) -> Option<KeyEvent> {
    let (shift, alt, ctrl) = (mods.shift, mods.alt, mods.ctrl);
    let with_mods = |kind| Some(KeyEvent { kind, shift, alt, ctrl, ..Default::default() });
    let bare = |kind| Some(KeyEvent { kind, ..Default::default() });
    match keysym {
        Keysym::Up => with_mods(KeyKind::Up),
        Keysym::Down => with_mods(KeyKind::Down),
        Keysym::Left => with_mods(KeyKind::Left),
        Keysym::Right => with_mods(KeyKind::Right),
        Keysym::Return | Keysym::KP_Enter => bare(KeyKind::Enter),
        Keysym::Escape => bare(KeyKind::Escape),
        Keysym::BackSpace => bare(KeyKind::Backspace),
        Keysym::Tab => bare(KeyKind::Tab),
        Keysym::Home | Keysym::KP_Home => with_mods(KeyKind::Home),
        Keysym::End | Keysym::KP_End => with_mods(KeyKind::End),
        Keysym::Delete | Keysym::KP_Delete => bare(KeyKind::Delete),
        _ => {
            let text = utf8.filter(|t| !t.is_empty())?;
            Some(KeyEvent { kind: KeyKind::Text, text: text.to_string(), shift, alt, ctrl, base_sym: base_sym(keysym) })
        }
    }
}

pub fn button_from_code(code: u32) -> Button {
    match code {
        BTN_LEFT => Button::Left,
        BTN_MIDDLE => Button::Middle,
        BTN_RIGHT => Button::Right,
        _ => Button::Other,
    }
}

/// Where the pointer is and the serials a popup grab or cursor change needs.
#[derive(Default)]
pub struct Pointer {
    pub focused: Option<WlSurface>,
    pub x: f64,
    pub y: f64,
    pub enter_serial: u32,
    pub button_serial: u32,
    pub shape_device: Option<WpCursorShapeDeviceV1>,
    hand: Option<bool>,
    /// Set while touch events are routed, so a finger never reshapes the mouse cursor.
    pub touching: bool,
}

impl Pointer {
    pub fn enter(&mut self, surface: &WlSurface, x: f64, y: f64, serial: u32) {
        self.focused = Some(surface.clone());
        (self.x, self.y, self.enter_serial) = (x, y, serial);
        // A new enter resets the cursor to whatever the surface was given before.
        self.hand = None;
    }

    pub fn leave(&mut self, surface: &WlSurface) {
        if self.focused.as_ref() == Some(surface) {
            self.focused = None;
        }
    }

    /// Clears the focus when it is one of `gone`, so late events for a destroyed surface find nothing.
    pub fn forget(&mut self, gone: &[ObjectId]) {
        if self.focused.as_ref().is_some_and(|s| gone.contains(&s.id())) {
            self.focused = None;
            self.hand = None;
        }
    }

    /// The pointing hand over clickable things, the default arrow elsewhere; an unchanged shape is not re-sent.
    pub fn set_cursor(&mut self, hand: bool) {
        if self.touching || self.hand == Some(hand) {
            return;
        }
        let Some(device) = &self.shape_device else {
            return;
        };
        device.set_shape(self.enter_serial, if hand { Shape::Pointer } else { Shape::Default });
        self.hand = Some(hand);
    }
}

/// How long a first finger's left press is held back, waiting for a second finger that makes it a right click.
pub const TWO_FINGER_WINDOW: std::time::Duration = std::time::Duration::from_millis(100);
/// How far the first finger may move before the wait ends early and the touch becomes a left press (a drag).
const TOUCH_SLOP: f64 = 8.0;

pub enum TouchPhase {
    Down {
        surface: WlSurface,
        serial: u32,
    },
    Motion,
    Up {
        serial: u32,
    },
    Cancel,
    /// The two-finger window of the down with this serial ran out.
    Timeout {
        serial: u32,
    },
}

/// What the first finger's press has become so far.
#[derive(Clone, Copy, Default)]
enum Held {
    /// Still waiting for a second finger; the left press is not sent yet.
    Waiting { serial: u32, time: u32 },
    #[default]
    Left,
    /// A second finger made it a right click, already sent; the rest of the touch only ends it.
    Right,
}

/// The one finger that drives the UI; a second finger inside the window turns it into a right click,
/// any other finger is ignored until the first lifts.
#[derive(Default)]
pub struct Touch {
    id: Option<i32>,
    surface: Option<WlSurface>,
    pos: (f64, f64),
    held: Held,
}

impl Touch {
    /// The pointer events a touch stands for. Down is an enter and a hover; its left press waits for
    /// [`TWO_FINGER_WINDOW`] and is sent on timeout, on lift or on a move past the slop, whichever comes
    /// first. A second finger before then is a right press and release instead. Up is a release then a
    /// leave (clearing hover), cancel the same with no serial. `pos` is ignored for up, cancel and timeout.
    // No swipe-to-scroll or long-press; map a vertical drag to `Axis` when lists need it.
    pub fn events(&mut self, phase: TouchPhase, id: i32, pos: (f64, f64), time: u32) -> Vec<PointerEvent> {
        use PointerEventKind::*;
        let second = match &phase {
            TouchPhase::Down { surface, .. } if self.id.is_none() => {
                (self.id, self.surface) = (Some(id), Some(surface.clone()));
                false
            }
            TouchPhase::Down { .. } if matches!(self.held, Held::Waiting { .. }) => true,
            TouchPhase::Down { .. } => return Vec::new(),
            TouchPhase::Cancel | TouchPhase::Timeout { .. } => false,
            _ if self.id != Some(id) => return Vec::new(),
            _ => false,
        };
        let Some(surface) = self.surface.clone() else {
            return Vec::new();
        };
        let (at, left) = (self.pos, |serial, time| Press { time, button: BTN_LEFT, serial });
        let events: Vec<(PointerEventKind, (f64, f64))> = match (phase, self.held) {
            (TouchPhase::Down { serial, .. }, _) if second => {
                self.held = Held::Right;
                vec![(Press { time, button: BTN_RIGHT, serial }, at), (Release { time, button: BTN_RIGHT, serial }, at)]
            }
            (TouchPhase::Down { serial, .. }, _) => {
                (self.pos, self.held) = (pos, Held::Waiting { serial, time });
                vec![(Enter { serial }, pos), (Motion { time }, pos)]
            }
            (TouchPhase::Timeout { serial }, Held::Waiting { serial: s, time }) if serial == s => {
                self.held = Held::Left;
                vec![(left(s, time), at)]
            }
            (TouchPhase::Timeout { .. }, _) | (TouchPhase::Motion, Held::Right) => Vec::new(),
            (TouchPhase::Motion, Held::Waiting { .. }) if (pos.0 - at.0).hypot(pos.1 - at.1) < TOUCH_SLOP => Vec::new(),
            (TouchPhase::Motion, held) => {
                self.pos = pos;
                let mut events = Vec::new();
                if let Held::Waiting { serial, time } = held {
                    // The press lands where the finger went down, then the drag moves on from there.
                    self.held = Held::Left;
                    events.push((left(serial, time), at));
                }
                events.push((Motion { time }, pos));
                events
            }
            (TouchPhase::Up { serial }, held) => {
                let mut events = Vec::new();
                if let Held::Waiting { serial, time } = held {
                    events.push((left(serial, time), at));
                }
                if !matches!(held, Held::Right) {
                    events.push((Release { time, button: BTN_LEFT, serial }, at));
                }
                events.push((Leave { serial }, at));
                events
            }
            (TouchPhase::Cancel, Held::Left) => {
                vec![(Release { time, button: BTN_LEFT, serial: 0 }, at), (Leave { serial: 0 }, at)]
            }
            (TouchPhase::Cancel, _) => vec![(Leave { serial: 0 }, at)],
        };
        if matches!(events.last(), Some((Leave { .. }, _))) {
            *self = Touch::default();
        }
        events.into_iter().map(|(kind, position)| PointerEvent { surface: surface.clone(), position, kind }).collect()
    }

    /// Whether the left press of the down with `serial` is still held back.
    pub fn waiting(&self, serial: u32) -> bool {
        matches!(self.held, Held::Waiting { serial: s, .. } if s == serial)
    }

    /// Ends the touch when its surface is one of `gone`.
    pub fn forget(&mut self, gone: &[ObjectId]) {
        if self.surface.as_ref().is_some_and(|s| gone.contains(&s.id())) {
            *self = Touch::default();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smithay_client_toolkit::seat::pointer::BTN_SIDE;

    fn none() -> Modifiers {
        Modifiers::default()
    }

    #[test]
    fn keyboard_translation() {
        let a = translate_key(Keysym::a, Some("a"), none()).unwrap();
        assert_eq!((a.kind, a.text.as_str(), a.base_sym), (KeyKind::Text, "a", Keysym::a.raw()));
        assert_eq!(translate_key(Keysym::Return, Some("\r"), none()).unwrap().kind, KeyKind::Enter);
        assert_eq!(translate_key(Keysym::KP_Enter, Some("\r"), none()).unwrap().kind, KeyKind::Enter);
        assert_eq!(translate_key(Keysym::Escape, Some("\u{1b}"), none()).unwrap().kind, KeyKind::Escape);
        assert_eq!(translate_key(Keysym::BackSpace, Some("\u{8}"), none()).unwrap().kind, KeyKind::Backspace);
        assert_eq!(translate_key(Keysym::Tab, Some("\t"), none()).unwrap().kind, KeyKind::Tab);
        assert!(translate_key(Keysym::Shift_L, None, none()).is_none(), "a modifier alone is no event");
        let ctrl = Modifiers { ctrl: true, ..none() };
        let ctrl_a = translate_key(Keysym::a, Some("\u{1}"), ctrl).unwrap();
        assert!(ctrl_a.ctrl && !ctrl_a.shift && ctrl_a.base_sym == Keysym::a.raw());
        let shift = Modifiers { shift: true, ..none() };
        let big = translate_key(Keysym::A, Some("A"), shift).unwrap();
        assert!(
            big.kind == KeyKind::Text && big.text == "A" && big.shift && big.base_sym == Keysym::a.raw(),
            "base_sym ignores shift"
        );
        let up = translate_key(Keysym::Up, None, shift).unwrap();
        assert!(up.kind == KeyKind::Up && up.shift);
        let home = translate_key(Keysym::KP_Home, None, Modifiers { alt: true, ..none() }).unwrap();
        assert!(home.kind == KeyKind::Home && home.alt);
        assert_eq!(translate_key(Keysym::KP_End, None, none()).unwrap().kind, KeyKind::End);
        let del = translate_key(Keysym::KP_Delete, None, shift).unwrap();
        assert!(del.kind == KeyKind::Delete && !del.shift, "Delete carries no modifiers, as Enter and Escape");
        let composed = translate_key(Keysym::eacute, Some("é"), none()).unwrap();
        assert_eq!((composed.kind, composed.text.as_str()), (KeyKind::Text, "é"));
        assert!(translate_key(Keysym::dead_acute, None, none()).is_none(), "a dead key while composing is no event");
    }

    struct Bare;

    impl
        wayland_client::Dispatch<
            wayland_client::protocol::wl_registry::WlRegistry,
            wayland_client::globals::GlobalListContents,
        > for Bare
    {
        fn event(
            _: &mut Self,
            _: &wayland_client::protocol::wl_registry::WlRegistry,
            _: wayland_client::protocol::wl_registry::Event,
            _: &wayland_client::globals::GlobalListContents,
            _: &wayland_client::Connection,
            _: &wayland_client::QueueHandle<Self>,
        ) {
        }
    }

    wayland_client::delegate_noop!(Bare: ignore wayland_client::protocol::wl_compositor::WlCompositor);
    wayland_client::delegate_noop!(Bare: ignore WlSurface);

    #[test]
    fn monitor_removal_drops_input_focus() {
        use wayland_client::protocol::wl_compositor::WlCompositor;
        let Ok(conn) = wayland_client::Connection::connect_to_env() else {
            println!("skipped: no wayland display");
            return;
        };
        let (globals, queue) = wayland_client::globals::registry_queue_init::<Bare>(&conn).unwrap();
        let qh = queue.handle();
        let compositor: WlCompositor = globals.bind(&qh, 1..=4, ()).unwrap();
        let (bar, other) = (compositor.create_surface(&qh, ()), compositor.create_surface(&qh, ()));
        let mut pointer = Pointer::default();
        pointer.enter(&bar, 3.0, 4.0, 7);
        pointer.forget(&[other.id()]);
        assert_eq!(pointer.focused.as_ref(), Some(&bar), "another surface going keeps the focus");
        pointer.forget(&[other.id(), bar.id()]);
        assert!(pointer.focused.is_none(), "the focused surface going clears the focus");
        bar.destroy();
        other.destroy();
    }

    #[test]
    fn touch_translation() {
        use wayland_client::protocol::wl_compositor::WlCompositor;
        let Ok(conn) = wayland_client::Connection::connect_to_env() else {
            println!("skipped: no wayland display");
            return;
        };
        let (globals, queue) = wayland_client::globals::registry_queue_init::<Bare>(&conn).unwrap();
        let qh = queue.handle();
        let compositor: WlCompositor = globals.bind(&qh, 1..=4, ()).unwrap();
        let surface = compositor.create_surface(&qh, ());
        let kinds =
            |events: &[PointerEvent]| events.iter().map(|e| std::mem::discriminant(&e.kind)).collect::<Vec<_>>();
        let d = |k: PointerEventKind| std::mem::discriminant(&k);
        let (enter, motion, press) = (
            d(PointerEventKind::Enter { serial: 0 }),
            d(PointerEventKind::Motion { time: 0 }),
            d(PointerEventKind::Press { time: 0, button: 0, serial: 0 }),
        );
        let (release, leave) =
            (d(PointerEventKind::Release { time: 0, button: 0, serial: 0 }), d(PointerEventKind::Leave { serial: 0 }));

        let down_at = |touch: &mut Touch, serial, id, pos| {
            touch.events(TouchPhase::Down { surface: surface.clone(), serial }, id, pos, 0)
        };
        let mut touch = Touch::default();

        // Hold, then drag: the press waits for the window, then a drag moves on.
        assert_eq!(kinds(&down_at(&mut touch, 5, 1, (10.0, 20.0))), [enter, motion], "the press is held back");
        assert!(touch.waiting(5));
        assert!(touch.events(TouchPhase::Motion, 1, (13.0, 20.0), 0).is_empty(), "a jitter inside the slop is nothing");
        assert!(
            touch.events(TouchPhase::Timeout { serial: 4 }, 0, (0.0, 0.0), 0).is_empty(),
            "a stale timer is nothing"
        );
        let pressed = touch.events(TouchPhase::Timeout { serial: 5 }, 0, (0.0, 0.0), 0);
        assert_eq!(kinds(&pressed), [press]);
        assert!(
            matches!(pressed[0].kind, PointerEventKind::Press { button: BTN_LEFT, serial: 5, .. })
                && pressed[0].position == (10.0, 20.0),
            "the timeout presses where the finger went down"
        );
        assert!(down_at(&mut touch, 6, 2, (0.0, 0.0)).is_empty(), "a second finger after the window is ignored");
        assert!(touch.events(TouchPhase::Motion, 2, (0.0, 0.0), 0).is_empty(), "and so is its motion");
        let moved = touch.events(TouchPhase::Motion, 1, (30.0, 40.0), 0);
        assert!(kinds(&moved) == [motion] && moved[0].position == (30.0, 40.0));
        let up = touch.events(TouchPhase::Up { serial: 7 }, 1, (0.0, 0.0), 0);
        assert_eq!(kinds(&up), [release, leave]);
        assert!(up.iter().all(|e| e.position == (30.0, 40.0)), "up lands where the finger last was");
        assert!(touch.events(TouchPhase::Up { serial: 8 }, 1, (0.0, 0.0), 0).is_empty(), "the slot is free after up");

        // A quick tap: lifting inside the window sends the press with no wait.
        down_at(&mut touch, 9, 1, (5.0, 5.0));
        let tap = touch.events(TouchPhase::Up { serial: 10 }, 1, (0.0, 0.0), 0);
        assert_eq!(kinds(&tap), [press, release, leave]);
        assert!(
            touch.events(TouchPhase::Timeout { serial: 9 }, 0, (0.0, 0.0), 0).is_empty(),
            "its timer finds nothing"
        );

        // A drag past the slop inside the window: press where it went down, then move.
        down_at(&mut touch, 11, 1, (0.0, 0.0));
        let drag = touch.events(TouchPhase::Motion, 1, (20.0, 0.0), 0);
        assert_eq!(kinds(&drag), [press, motion]);
        assert!(drag[0].position == (0.0, 0.0) && drag[1].position == (20.0, 0.0));
        assert!(!touch.waiting(11));
        touch.events(TouchPhase::Up { serial: 12 }, 1, (0.0, 0.0), 0);

        // Two fingers inside the window: a right click where the first one is, then nothing until it lifts.
        down_at(&mut touch, 13, 1, (7.0, 8.0));
        let right = down_at(&mut touch, 14, 2, (50.0, 50.0));
        assert_eq!(kinds(&right), [press, release]);
        assert!(right.iter().all(|e| {
            e.position == (7.0, 8.0)
                && matches!(
                    e.kind,
                    PointerEventKind::Press { button: BTN_RIGHT, serial: 14, .. }
                        | PointerEventKind::Release { button: BTN_RIGHT, serial: 14, .. }
                )
        }));
        assert!(touch.events(TouchPhase::Timeout { serial: 13 }, 0, (0.0, 0.0), 0).is_empty(), "no left press follows");
        assert!(touch.events(TouchPhase::Motion, 1, (90.0, 90.0), 0).is_empty(), "nor a drag");
        assert!(down_at(&mut touch, 15, 3, (0.0, 0.0)).is_empty(), "a third finger is ignored");
        assert_eq!(kinds(&touch.events(TouchPhase::Up { serial: 16 }, 1, (0.0, 0.0), 0)), [leave]);

        down_at(&mut touch, 17, 3, (1.0, 1.0));
        assert_eq!(
            kinds(&touch.events(TouchPhase::Cancel, 0, (0.0, 0.0), 0)),
            [leave],
            "cancel while waiting presses nothing"
        );
        down_at(&mut touch, 18, 3, (1.0, 1.0));
        touch.events(TouchPhase::Timeout { serial: 18 }, 0, (0.0, 0.0), 0);
        assert_eq!(kinds(&touch.events(TouchPhase::Cancel, 0, (0.0, 0.0), 0)), [release, leave]);
        assert!(touch.events(TouchPhase::Cancel, 0, (0.0, 0.0), 0).is_empty(), "cancel with no touch is nothing");

        touch.events(TouchPhase::Down { surface: surface.clone(), serial: 10 }, 4, (1.0, 1.0), 0);
        touch.forget(&[surface.id()]);
        assert!(touch.events(TouchPhase::Motion, 4, (2.0, 2.0), 0).is_empty(), "a destroyed surface ends the touch");
        surface.destroy();
    }

    #[test]
    fn input_convert() {
        assert_eq!(button_from_code(BTN_LEFT), Button::Left);
        assert_eq!(button_from_code(BTN_MIDDLE), Button::Middle);
        assert_eq!(button_from_code(BTN_RIGHT), Button::Right);
        assert_eq!(button_from_code(BTN_SIDE), Button::Other);
    }
}
