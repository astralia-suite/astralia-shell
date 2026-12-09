//! Desktop widget sizes, from the approved design (`local/widgets/design.py`, D1 translucent).

/// How opaque a card face is; the wallpaper shows through the rest.
pub const FACE_ALPHA: f32 = 0.70;
pub const OUTLINE: f32 = 3.0;
/// The ink shadow under a translucent card or badge.
pub const SHADOW_DX: f32 = 3.0;
pub const SHADOW_DY: f32 = 5.0;
pub const SHADOW_ALPHA: f32 = 0.55;
/// The thin paper line just inside a card's outline.
pub const RIM: f32 = 1.5;
pub const RIM_ALPHA: f32 = 0.7;
pub const CARD_RADIUS: f32 = 20.0;
/// The offset of the solid tags' shadows.
pub const TAG_SHADOW: f32 = 4.0;

pub const CLOCK_PX: i32 = 120;
pub const CLOCK_EDGE: f32 = 4.0;
pub const SECONDS_GAP: f32 = 14.0;
pub const SECONDS_TOP: f32 = 34.0;
pub const SECONDS_W: f32 = 74.0;
pub const SECONDS_H: f32 = 46.0;
pub const SECONDS_PX: i32 = 24;
pub const DATE_TOP: f32 = 150.0;
pub const DATE_LEFT: f32 = 6.0;
pub const DATE_H: f32 = 42.0;
pub const DATE_PAD: f32 = 18.0;
pub const DATE_PX: i32 = 20;

pub const CALENDAR_W: f32 = 420.0;
pub const CALENDAR_H: f32 = 340.0;
/// How far the month tag sits above the card.
pub const MONTH_RISE: f32 = 18.0;
pub const MONTH_W: f32 = 200.0;
pub const MONTH_H: f32 = 44.0;
pub const MONTH_PX: i32 = 20;
pub const CALENDAR_SIDE: f32 = 18.0;
pub const WEEKDAY_Y: f32 = 50.0;
pub const WEEKDAY_PX: i32 = 17;
pub const FIRST_ROW_Y: f32 = 90.0;
pub const ROW_H: f32 = 46.0;
pub const DAY_PX: i32 = 19;
pub const TODAY_W: f32 = 42.0;
pub const TODAY_H: f32 = 38.0;

pub const MEDIA_W: f32 = 520.0;
pub const MEDIA_H: f32 = 150.0;
pub const COVER: f32 = 118.0;
/// The cover's ink rim around the art.
pub const COVER_RIM: f32 = 4.0;
pub const COVER_HOLE: f32 = 12.0;
pub const PROGRESS_STROKE: f32 = 6.0;
/// The progress ring's middle, out from the cover's centre.
pub const PROGRESS_RADIUS: f32 = 66.0;
pub const MEDIA_TEXT_X: f32 = 150.0;
pub const TITLE_Y: f32 = 26.0;
pub const TITLE_PX: i32 = 22;
pub const ARTIST_Y: f32 = 56.0;
pub const ARTIST_PX: i32 = 18;
pub const BUTTON: f32 = 48.0;
pub const BUTTON_Y: f32 = 112.0;
pub const BUTTON_FIRST_X: f32 = 170.0;
pub const BUTTON_STEP: f32 = 76.0;
pub const BUTTON_ICON_PX: i32 = 22;

pub const BADGE: f32 = 112.0;
pub const BADGE_GAP: f32 = 20.0;
pub const GAUGE_INSET: f32 = 16.0;
pub const GAUGE_STROKE: f32 = 11.0;
pub const BADGE_VALUE_PX: i32 = 26;
pub const LABEL_W: f32 = 60.0;
pub const LABEL_H: f32 = 28.0;
pub const LABEL_PX: i32 = 15;

/// The paper frame around a sticker's image, and its tilt in degrees (clockwise).
pub const FRAME: f32 = 14.0;
pub const FRAME_RADIUS: f32 = 36.0;
pub const PHOTO_RADIUS: f32 = 24.0;
pub const STICKER_TILT: f32 = 6.0;

pub const TAPE_W: f32 = 70.0;
pub const TAPE_H: f32 = 22.0;
pub const TAPE_STRIPE: f32 = 13.0;
pub const TAPE_ALPHA: f32 = 0.82;
