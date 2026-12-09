//! Where a widget sits: its scaled, quarter-turned box on the output, and the way back from a
//! surface point into its panel's own coordinates.

use crate::config::settings::WidgetSpec;
use crate::render::geometry::Rect;
use crate::wayland::render::renderer::Affine2D;

/// The upright box a widget covers. `size` is what its panel paints untransformed (card and
/// rollers); it is scaled, a quarter turn swaps its sides, and its top-left is the spec's `x`/`y`.
pub fn bounds(spec: &WidgetSpec, size: (f32, f32)) -> Rect {
    let (w, h) = (size.0 * spec.scale, size.1 * spec.scale);
    let (w, h) = if spec.rotation % 180 == 90 {
        (h, w)
    } else {
        (w, h)
    };
    Rect {
        x: spec.x,
        y: spec.y,
        w,
        h,
    }
}

/// The untransformed box the panel paints in, centred on `bounds`; a canvas group over it with the
/// spec's scale and turn lands exactly on `bounds`.
pub fn group(spec: &WidgetSpec, size: (f32, f32)) -> Rect {
    let b = bounds(spec, size);
    Rect {
        x: b.x + (b.w - size.0) / 2.0,
        y: b.y + (b.h - size.1) / 2.0,
        w: size.0,
        h: size.1,
    }
}

/// The transform the canvas applies to `group`: scale and turn about its centre.
fn model(spec: &WidgetSpec, g: Rect) -> Affine2D {
    let (cx, cy) = (g.x + g.w / 2.0, g.y + g.h / 2.0);
    Affine2D::translation(cx, cy)
        .compose(&Affine2D::scaling(spec.scale))
        .compose(&Affine2D::rotation_deg(spec.rotation as f32))
        .compose(&Affine2D::translation(-cx, -cy))
}

/// A surface point in the panel's own coordinates, as if it were painted with no transform.
pub fn to_local(spec: &WidgetSpec, size: (f32, f32), x: f64, y: f64) -> (f64, f64) {
    let g = group(spec, size);
    let (lx, ly) = model(spec, g)
        .invert()
        .map_or((x as f32, y as f32), |m| m.apply(x as f32, y as f32));
    (f64::from(lx - g.x), f64::from(ly - g.y))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::settings::WidgetKind;

    fn spec(scale: f32, rotation: i32) -> WidgetSpec {
        WidgetSpec {
            scale,
            rotation,
            ..WidgetSpec::at(WidgetKind::Clock, 100.0, 50.0)
        }
    }

    fn near(a: (f64, f64), b: (f64, f64)) -> bool {
        (a.0 - b.0).abs() < 1e-3 && (a.1 - b.1).abs() < 1e-3
    }

    #[test]
    fn placement() {
        let size = (40.0, 20.0);
        assert_eq!(
            bounds(&spec(1.0, 0), size),
            Rect {
                x: 100.0,
                y: 50.0,
                w: 40.0,
                h: 20.0
            }
        );
        assert_eq!(
            bounds(&spec(2.0, 90), size),
            Rect {
                x: 100.0,
                y: 50.0,
                w: 40.0,
                h: 80.0
            },
            "scaled, sides swapped"
        );
        assert_eq!(
            group(&spec(1.0, 0), size),
            Rect {
                x: 100.0,
                y: 50.0,
                w: 40.0,
                h: 20.0
            },
            "no transform, the group is the box"
        );
        let g = group(&spec(1.0, 90), size);
        assert_eq!(
            (g.x + g.w / 2.0, g.y + g.h / 2.0),
            (110.0, 70.0),
            "the group shares the box's centre"
        );

        assert!(
            near(to_local(&spec(1.0, 0), size, 105.0, 52.0), (5.0, 2.0)),
            "untransformed: just the offset"
        );
        assert!(
            near(to_local(&spec(2.0, 0), size, 110.0, 54.0), (5.0, 2.0)),
            "scaled: halved"
        );
        // Turned clockwise, the panel's top-left corner is at the box's top-right.
        assert!(
            near(to_local(&spec(1.0, 90), size, 120.0, 50.0), (0.0, 0.0)),
            "{:?}",
            to_local(&spec(1.0, 90), size, 120.0, 50.0)
        );
        assert!(
            near(to_local(&spec(1.0, 90), size, 100.0, 90.0), (40.0, 20.0)),
            "and its bottom-right at the box's bottom-left"
        );
        assert!(
            near(to_local(&spec(1.0, 180), size, 140.0, 70.0), (0.0, 0.0)),
            "half a turn: corners swap diagonally"
        );
    }
}
