//! Desktop widgets: bar panels kept open at fixed spots on an output, under its windows.

pub mod edit;
pub mod model;
pub mod wayland;

use crate::config::panel_config as cfg;
use crate::config::settings::WidgetSpec;
use crate::modules::bar::panel::core::panel::{ContentBase, PanelContent, PanelPaint};
use crate::modules::bar::panel::core::widgets;
use crate::render::canvas::{Canvas, FontFamily, GroupOptions, NO_IMAGE, TextStyle};
use crate::render::geometry::Rect;
use crate::render::icons;
use crate::render::theme::palette;
use crate::render::tokens::WHITE;

const ICON_STYLE: TextStyle = TextStyle { family: FontFamily::Icon, px: cfg::ICON_PX, bold: false, max_width: 0, wrap: false };

/// The topmost card under `(x, y)`; later cards paint over earlier ones.
pub fn widget_at(cards: &[Rect], x: f64, y: f64) -> Option<usize> {
    cards.iter().rposition(|c| c.w > 0.0 && c.contains(x, y))
}

/// An image file, cropped to fill a `w` × `h` card.
pub struct StickerContent {
    base: ContentBase,
    path: String,
    w: f32,
    h: f32,
}

impl StickerContent {
    pub fn new(spec: &WidgetSpec) -> StickerContent {
        StickerContent { base: ContentBase::default(), path: spec.path.clone(), w: spec.w, h: spec.h }
    }
}

impl PanelContent for StickerContent {
    fn base(&self) -> &ContentBase {
        &self.base
    }
    fn base_mut(&mut self) -> &mut ContentBase {
        &mut self.base
    }
    fn title(&self) -> &str {
        "Sticker"
    }
    fn has_header(&self) -> bool {
        false
    }
    fn width(&self) -> f32 {
        self.w + 2.0 * cfg::PADDING
    }
    fn max_height(&self) -> f32 {
        self.h + 2.0 * cfg::PADDING
    }
    fn content_height(&mut self, _canvas: &mut dyn Canvas) -> f32 {
        self.h
    }
    fn paint(&mut self, canvas: &mut dyn Canvas, view: Rect, _scroll: f32, _paint: &mut PanelPaint) {
        let r = Rect { x: view.x, y: view.y, w: self.w, h: self.h };
        let image = if self.path.is_empty() { NO_IMAGE } else { canvas.thumbnail(&self.path, self.w.max(self.h).ceil() as i32) };
        let size = if image == NO_IMAGE { Default::default() } else { canvas.image_size(image) };
        if size.w <= 0.0 || size.h <= 0.0 {
            widgets::centered_text(canvas, icons::WALLPAPER, &ICON_STYLE, r, palette().text_dim);
            return;
        }
        let scale = (r.w / size.w).max(r.h / size.h);
        let (w, h) = (size.w * scale, size.h * scale);
        canvas.begin_group(r, GroupOptions { clip: true, ..GroupOptions::default() });
        canvas.draw_image(image, Rect { x: (r.w - w) / 2.0, y: (r.h - h) / 2.0, w, h }, WHITE);
        canvas.end_group();
    }
    fn scrollable(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widget_hit() {
        let a = Rect { x: 0.0, y: 0.0, w: 100.0, h: 100.0 };
        let b = Rect { x: 50.0, y: 50.0, w: 100.0, h: 100.0 };
        let cards = [a, b, Rect::default()];
        assert_eq!(widget_at(&cards, 10.0, 10.0), Some(0));
        assert_eq!(widget_at(&cards, 60.0, 60.0), Some(1), "the later card is on top");
        assert_eq!(widget_at(&cards, 140.0, 140.0), Some(1));
        assert_eq!(widget_at(&cards, 0.0, 0.0), Some(0));
        assert_eq!(widget_at(&cards, 300.0, 5.0), None);
        assert_eq!(widget_at(&[Rect::default()], 0.0, 0.0), None, "a closed widget's empty card is never hit");
    }
}
