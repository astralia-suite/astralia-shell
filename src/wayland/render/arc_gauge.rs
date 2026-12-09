//! The segmented ring gauge, rasterised with cairo and cached per size, value and colour.

use pangocairo::cairo;

use super::renderer::{Renderer, Texture};
use super::text::{Raster, unpremultiply_bgra};
use super::texture_cache::TextureCache;
use crate::render::tokens::Color;

const SEGMENTS: i32 = 10;
const SEGMENT_GAP_DEG: f32 = 6.0;

/// Values are bucketed to whole percents so a moving value reuses textures.
pub fn cached_arc_gauge<'c>(
    cache: &'c mut TextureCache,
    renderer: &Renderer,
    scale: i32,
    diameter: f32,
    stroke: f32,
    value01: f32,
    color: Color,
) -> Option<&'c Texture> {
    let px_diameter = (diameter * scale as f32) as i32;
    let bucket = (value01.clamp(0.0, 1.0) * 100.0).round() as i32;
    let channel = |c: f32| (c * 255.0) as i32;
    let key = format!(
        "arc_gauge:{px_diameter}:{}:{bucket}:{},{},{}",
        (stroke * scale as f32) as i32,
        channel(color.r),
        channel(color.g),
        channel(color.b)
    );
    cache.get(renderer, &key, || {
        rasterize(px_diameter, stroke * scale as f32, bucket, color, scale).unwrap_or_default()
    })
}

fn rasterize(
    px_diameter: i32,
    px_stroke: f32,
    bucket: i32,
    color: Color,
    scale: i32,
) -> Option<Raster> {
    let mut surface =
        cairo::ImageSurface::create(cairo::Format::ARgb32, px_diameter, px_diameter).ok()?;
    {
        let cr = cairo::Context::new(&surface).ok()?;
        let c = px_diameter as f32 / 2.0;
        let radius = c - px_stroke / 2.0;
        let start = -std::f32::consts::FRAC_PI_2;
        let step = std::f32::consts::TAU / SEGMENTS as f32;
        let gap = SEGMENT_GAP_DEG.to_radians();
        let span = step - gap;
        cr.set_line_width(px_stroke as f64);
        cr.set_line_cap(cairo::LineCap::Butt);
        let lit = bucket as f32 / 100.0 * SEGMENTS as f32;
        let (r, g, b) = (color.r as f64, color.g as f64, color.b as f64);
        for i in 0..SEGMENTS {
            let seg_start = start + i as f32 * step + gap / 2.0;
            cr.set_source_rgba(r, g, b, 0.15);
            cr.arc(
                c as f64,
                c as f64,
                radius as f64,
                seg_start as f64,
                (seg_start + span) as f64,
            );
            cr.stroke().ok()?;
            let fill = (lit - i as f32).clamp(0.0, 1.0);
            if fill > 0.0 {
                cr.set_source_rgba(r, g, b, color.a as f64);
                cr.arc(
                    c as f64,
                    c as f64,
                    radius as f64,
                    seg_start as f64,
                    (seg_start + span * fill) as f64,
                );
                cr.stroke().ok()?;
            }
        }
    }
    surface.flush();
    let stride = surface.stride();
    let data = surface.data().ok()?;
    Some(Raster {
        width: px_diameter,
        height: px_diameter,
        scale,
        rgba: unpremultiply_bgra(&data, px_diameter, px_diameter, stride),
    })
}

/// A smooth ring: a full `track` circle, then `color` from 12 o'clock clockwise to `value`, with
/// round ends. Cached per size, stroke, whole percent and both colours.
#[allow(clippy::too_many_arguments)]
pub fn cached_ring<'c>(
    cache: &'c mut TextureCache,
    renderer: &Renderer,
    scale: i32,
    diameter: f32,
    stroke: f32,
    value01: f32,
    color: Color,
    track: Color,
) -> Option<&'c Texture> {
    let px_diameter = (diameter * scale as f32) as i32;
    let bucket = (value01.clamp(0.0, 1.0) * 100.0).round() as i32;
    let rgba = |c: Color| [c.r, c.g, c.b, c.a].map(|v| (v * 255.0) as i32);
    let key = format!(
        "ring:{px_diameter}:{}:{bucket}:{:?}:{:?}",
        (stroke * scale as f32) as i32,
        rgba(color),
        rgba(track)
    );
    cache.get(renderer, &key, || {
        rasterize_ring(
            px_diameter,
            stroke * scale as f32,
            bucket,
            color,
            track,
            scale,
        )
        .unwrap_or_default()
    })
}

fn rasterize_ring(
    px_diameter: i32,
    px_stroke: f32,
    bucket: i32,
    color: Color,
    track: Color,
    scale: i32,
) -> Option<Raster> {
    let mut surface =
        cairo::ImageSurface::create(cairo::Format::ARgb32, px_diameter, px_diameter).ok()?;
    {
        let cr = cairo::Context::new(&surface).ok()?;
        let c = f64::from(px_diameter) / 2.0;
        let radius = c - f64::from(px_stroke) / 2.0;
        let start = -std::f64::consts::FRAC_PI_2;
        cr.set_line_width(f64::from(px_stroke));
        cr.set_source_rgba(
            f64::from(track.r),
            f64::from(track.g),
            f64::from(track.b),
            f64::from(track.a),
        );
        cr.arc(c, c, radius, 0.0, std::f64::consts::TAU);
        cr.stroke().ok()?;
        if bucket > 0 {
            cr.set_line_cap(cairo::LineCap::Round);
            cr.set_source_rgba(
                f64::from(color.r),
                f64::from(color.g),
                f64::from(color.b),
                f64::from(color.a),
            );
            cr.arc(
                c,
                c,
                radius,
                start,
                start + std::f64::consts::TAU * f64::from(bucket) / 100.0,
            );
            cr.stroke().ok()?;
        }
    }
    surface.flush();
    let stride = surface.stride();
    let data = surface.data().ok()?;
    Some(Raster {
        width: px_diameter,
        height: px_diameter,
        scale,
        rgba: unpremultiply_bgra(&data, px_diameter, px_diameter, stride),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pixel at `(x, y)` of a raster, RGBA.
    fn at(r: &Raster, x: i32, y: i32) -> [u8; 4] {
        let i = ((y * r.width + x) * 4) as usize;
        [r.rgba[i], r.rgba[i + 1], r.rgba[i + 2], r.rgba[i + 3]]
    }

    #[test]
    fn ring_fills_clockwise_from_the_top() {
        let red = Color {
            r: 1.0,
            g: 0.0,
            b: 0.0,
            a: 1.0,
        };
        let track = Color {
            r: 0.0,
            g: 0.0,
            b: 1.0,
            a: 1.0,
        };
        let empty = rasterize_ring(100, 10.0, 0, red, track, 1).unwrap();
        // 3 o'clock on the ring, 5 px in from the right edge.
        assert!(
            at(&empty, 95, 50)[2] > 200 && at(&empty, 95, 50)[0] < 50,
            "0 %: only the track"
        );
        let quarter = rasterize_ring(100, 10.0, 25, red, track, 1).unwrap();
        assert!(
            at(&quarter, 95, 40)[0] > 200,
            "25 %: lit just above 3 o'clock"
        );
        assert!(
            at(&quarter, 5, 50)[2] > 200 && at(&quarter, 5, 50)[0] < 50,
            "and not at 9 o'clock"
        );
        assert_eq!(at(&quarter, 50, 50)[3], 0, "the middle stays empty");
        let full = rasterize_ring(100, 10.0, 100, red, track, 1).unwrap();
        assert!(at(&full, 5, 50)[0] > 200, "100 %: lit all round");
    }
}
