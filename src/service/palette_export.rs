use std::path::{Path, PathBuf};

use crate::render::oklab::{color_from_oklch, contrast_ratio, oklch_from_color};
use crate::render::theme::Theme;
use crate::render::tokens::{Color, lerp_color};

const BRIGHT_MIX: f32 = 0.2;
const MIN_CONTRAST: f32 = 4.5;
const LIGHTNESS_STEP: f32 = 0.01;
const MAX_STEPS: i32 = 100;

fn hex_of(c: Color) -> u32 {
    let channel = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    channel(c.r) << 16 | channel(c.g) << 8 | channel(c.b)
}

/// The backdrop of the rain, visualizer and bamboo windows, opaque: astralia-term applies its own opacity.
fn term_bg(theme: &Theme) -> Color {
    Color { a: 1.0, ..theme.window_backdrop }
}

/// Lightens the colour until it reads on `bg`.
fn readable(c: Color, bg: Color) -> Color {
    let mut lch = oklch_from_color(c);
    let mut out = c;
    for _ in 0..MAX_STEPS {
        if contrast_ratio(out, bg) >= MIN_CONTRAST {
            break;
        }
        lch.l = (lch.l + LIGHTNESS_STEP).clamp(0.0, 1.0);
        out = color_from_oklch(lch, c.a);
    }
    out
}

/// OKLCH lightness of the grey ramp on the background: bright black, white, default text, bright white.
/// Fixed rather than taken from the theme's text, which a light wallpaper makes dark: lifted to
/// the contrast floor, every grey landed on one colour and text on a grey highlight vanished.
const GREY_L: [f32; 4] = [0.51, 0.84, 0.93, 0.97];
const GREY_CHROMA: f32 = 0.03;

/// A grey tinted with the theme's text hue.
fn grey(theme: &Theme, lightness: f32) -> Color {
    let mut lch = oklch_from_color(theme.text);
    lch.l = lightness;
    lch.c = lch.c.min(GREY_CHROMA);
    color_from_oklch(lch, 1.0)
}

fn term_fg(theme: &Theme) -> Color {
    grey(theme, GREY_L[2])
}

fn ansi_colors(theme: &Theme) -> [Color; 16] {
    let bg = term_bg(theme);
    let readable = |c| readable(c, bg);
    let text = grey(theme, GREY_L[3]);
    let bright = |c| readable(lerp_color(c, text, BRIGHT_MIX));
    let critical = readable(theme.critical);
    let green = readable(theme.pop_a);
    let yellow = readable(theme.warn);
    let blue = readable(theme.pop_b);
    let magenta = readable(theme.accent);
    let cyan = readable(theme.accent_alt);
    [
        theme.ink,
        critical,
        green,
        yellow,
        blue,
        magenta,
        cyan,
        grey(theme, GREY_L[1]),
        grey(theme, GREY_L[0]),
        bright(critical),
        bright(green),
        bright(yellow),
        bright(blue),
        bright(magenta),
        bright(cyan),
        text,
    ]
}

pub fn palette_export_path_in(state_home: &str, home: &str) -> PathBuf {
    let name = "palette";
    if state_home.starts_with('/') {
        return PathBuf::from(state_home).join("astralia").join(name);
    }
    if !home.is_empty() {
        return PathBuf::from(home).join(".local/state/astralia").join(name);
    }
    PathBuf::new()
}

/// `$XDG_STATE_HOME/astralia/palette`.
pub fn palette_export_path() -> PathBuf {
    let var = |name| std::env::var(name).unwrap_or_default();
    palette_export_path_in(&var("XDG_STATE_HOME"), &var("HOME"))
}

/// Terminal colours as `key=rrggbb` lines.
pub fn palette_export_text(theme: &Theme) -> String {
    let mut text = format!(
        "fg={:06x}\nbg={:06x}\ncursor={:06x}\n",
        hex_of(term_fg(theme)),
        hex_of(term_bg(theme)),
        hex_of(readable(theme.accent, term_bg(theme)))
    );
    for (i, c) in ansi_colors(theme).iter().enumerate() {
        text += &format!("color{i}={:06x}\n", hex_of(*c));
    }
    text
}

pub fn palette_export_css(theme: &Theme) -> String {
    let entries = [
        ("astralia-ink", theme.ink, ""),
        ("astralia-paper", theme.paper, ""),
        ("astralia-surface", theme.surface, ""),
        ("astralia-surface-alt", theme.surface_alt, ""),
        ("astralia-accent", theme.accent, ""),
        ("astralia-accent-alt", theme.accent_alt, ""),
        ("astralia-pop-a", theme.pop_a, ""),
        ("astralia-pop-b", theme.pop_b, ""),
        ("astralia-pop-c", theme.pop_c, ""),
        ("astralia-critical", theme.critical, ""),
        ("astralia-warn", theme.warn, ""),
        ("astralia-text-muted", theme.text_muted, ""),
        ("zen-primary-color", theme.accent, " !important"),
        ("zen-colors-primary", theme.text, " !important"),
        ("zen-colors-secondary", theme.surface_alt, " !important"),
        ("zen-colors-tertiary", theme.paper, " !important"),
        ("zen-colors-border", theme.surface_alt, " !important"),
        ("zen-colors-input-bg", theme.surface, " !important"),
    ];
    let mut css = String::from(":root {\n");
    for (name, c, flag) in entries {
        css += &format!("  --{name}: #{:06x}{flag};\n", hex_of(c));
    }
    // The Transparent Zen mod paints the browser background from this variable, so keep the backdrop's alpha.
    let backdrop = theme.window_backdrop;
    let alpha = (backdrop.a.clamp(0.0, 1.0) * 255.0).round() as u32;
    css += &format!("  --mod-sameerasw-zen_transparency_color: #{:06x}{alpha:02x} !important;\n", hex_of(backdrop));
    css + "}\n"
}

/// The Code - OSS colours that take the backdrop.
const CODE_BACKGROUNDS: [&str; 12] = [
    "activityBar.background",
    "breadcrumb.background",
    "editor.background",
    "editorGroupHeader.tabsBackground",
    "panel.background",
    "sideBar.background",
    "statusBar.background",
    "tab.activeBackground",
    "tab.inactiveBackground",
    "terminal.background",
    "titleBar.activeBackground",
    "titleBar.inactiveBackground",
];

/// Code resolves an include against the extension folder, never as absolute: climb past `/` from any depth.
// ponytail: Arch `code` package path; other builds of Code need their own.
const CODE_BASE_THEME: &str =
    "../../../../../../../../../../../../../../../../usr/lib/code/extensions/theme-defaults/themes/dark_modern.json";

/// A Code - OSS colour theme: Dark Modern on the opaque backdrop, the compositor applies the opacity.
pub fn palette_export_code(theme: &Theme) -> String {
    let bg = format!("#{:06x}", hex_of(term_bg(theme)));
    let colors: serde_json::Map<_, _> =
        CODE_BACKGROUNDS.iter().map(|key| (key.to_string(), bg.as_str().into())).collect();
    let theme = serde_json::json!({ "name": "Astralia", "include": CODE_BASE_THEME, "colors": colors });
    format!("{theme:#}\n")
}

fn write_atomic(path: &Path, text: &str) -> bool {
    let mut temp = path.as_os_str().to_owned();
    temp.push(".tmp");
    if let Err(e) = std::fs::write(&temp, text) {
        ::log::error!("palette export: cannot write {}: {e}", Path::new(&temp).display());
        return false;
    }
    if let Err(e) = std::fs::rename(&temp, path) {
        ::log::error!("palette export: cannot rename onto {}: {e}", path.display());
        return false;
    }
    true
}

/// Writes `path`, `path.css` and `path-code.json`, creating the directory first.
pub fn export_palette(theme: &Theme, path: &Path) -> bool {
    let Some(dir) = path.parent().filter(|_| !path.as_os_str().is_empty()) else {
        return false;
    };
    if let Err(e) = std::fs::create_dir_all(dir) {
        ::log::error!("palette export: cannot create {}: {e}", dir.display());
        return false;
    }
    let sibling = |suffix: &str| {
        let mut name = path.as_os_str().to_owned();
        name.push(suffix);
        PathBuf::from(name)
    };
    let plain = write_atomic(path, &palette_export_text(theme));
    let styled = write_atomic(&sibling(".css"), &palette_export_css(theme));
    let code = write_atomic(&sibling("-code.json"), &palette_export_code(theme));
    plain && styled && code
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::oklab::contrast_ratio;
    use crate::render::palette_extract::{Extraction, Seed};
    use crate::render::theme::theme_from_seed;

    fn base_extraction() -> Extraction {
        Extraction { seeds: vec![Seed { hue: 195.0, chroma: 0.09, lightness: 0.75 }], found: true, tone: 0.9 }
    }

    fn hex(c: Color) -> String {
        format!(
            "{:02x}{:02x}{:02x}",
            (c.r * 255.0 + 0.5) as i32,
            (c.g * 255.0 + 0.5) as i32,
            (c.b * 255.0 + 0.5) as i32
        )
    }

    #[test]
    fn neutrals_stay_apart() {
        let l = |c: Color| oklch_from_color(c).l;
        for tone in [0.9, 0.5, 0.2] {
            for hue in [30.0, 120.0, 195.0, 280.0] {
                let seed = Seed { hue, chroma: 0.09, lightness: 0.75 };
                let theme = theme_from_seed(&Extraction { seeds: vec![seed], found: true, tone });
                let colors = ansi_colors(&theme);
                let fg = term_fg(&theme);
                let at = format!("tone {tone} hue {hue}");
                assert!(contrast_ratio(fg, colors[8]) >= 4.5, "default text reads on bright black ({at})");
                assert!(contrast_ratio(colors[15], colors[8]) >= 4.5, "bright white reads on bright black ({at})");
                assert!(contrast_ratio(colors[7], colors[8]) >= 3.0, "white reads on bright black ({at})");
                assert!(
                    contrast_ratio(colors[8], term_bg(&theme)) >= 3.0,
                    "bright black reads on the background ({at})"
                );
                assert!(contrast_ratio(fg, colors[0]) >= 7.0, "default text reads on black ({at})");
                for i in 1..7 {
                    assert!(l(colors[i + 8]) >= l(colors[i]), "bright color{} is not darker ({at})", i + 8);
                }
            }
        }
    }

    #[test]
    fn palette_export() {
        let theme = theme_from_seed(&base_extraction());
        let text = palette_export_text(&theme);
        assert_eq!(text.matches('\n').count(), 19, "the export lists fg, bg, cursor and sixteen ANSI colors");
        assert!(text.starts_with("fg="));
        assert!(text.contains(&format!("bg={}\n", hex(theme.window_backdrop))));
        assert!(text.contains(&format!("color0={}\n", hex(theme.ink))));
        assert!(text.contains(&format!("color15={}\n", hex(grey(&theme, GREY_L[3])))));
        assert!(text.contains(&format!("fg={}\n", hex(term_fg(&theme)))));
        for tone in [0.9, 0.5, 0.2] {
            let themed = theme_from_seed(&Extraction { tone, ..base_extraction() });
            let themed_text = palette_export_text(&themed);
            for key in (1..=15).filter(|&i| i != 8).map(|i| format!("\ncolor{i}=")).chain(["fg=".to_string()]) {
                let at = themed_text.find(&key).unwrap() + key.len();
                let value = u32::from_str_radix(&themed_text[at..at + 6], 16).unwrap();
                let c = Color {
                    r: (value >> 16 & 0xff) as f32 / 255.0,
                    g: (value >> 8 & 0xff) as f32 / 255.0,
                    b: (value & 0xff) as f32 / 255.0,
                    a: 1.0,
                };
                assert!(
                    contrast_ratio(c, term_bg(&themed)) >= 4.4,
                    "{key} is readable on the terminal's background (tone {tone})"
                );
            }
        }

        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("nested/palette");
        assert!(export_palette(&theme, &file), "export creates the missing directories");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
        assert!(!dir.path().join("nested/palette.tmp").exists(), "no temporary file is left behind");
        let css = palette_export_css(&theme);
        assert!(css.starts_with(":root {") && css.ends_with('\n'));
        assert!(css.contains(&format!("--astralia-accent: #{};", hex(theme.accent))));
        assert!(css.contains(&format!("--zen-primary-color: #{} !important;", hex(theme.accent))));
        assert!(css.contains(&format!("--zen-colors-tertiary: #{} !important;", hex(theme.paper))));
        assert!(css.contains(&format!(
            "--mod-sameerasw-zen_transparency_color: #{}b3 !important;",
            hex(theme.window_backdrop)
        )));
        assert_eq!(std::fs::read_to_string(dir.path().join("nested/palette.css")).unwrap(), css);
        let code = std::fs::read_to_string(dir.path().join("nested/palette-code.json")).unwrap();
        let code: serde_json::Value = serde_json::from_str(&code).unwrap();
        for key in CODE_BACKGROUNDS {
            assert_eq!(code["colors"][key], format!("#{}", hex(theme.window_backdrop)), "{key} takes the backdrop");
        }
        let other = Theme { ink: theme.paper, ..theme };
        assert!(export_palette(&other, &file), "export overwrites an existing file");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), palette_export_text(&other));
        assert!(!export_palette(&theme, std::path::Path::new("")), "an empty path is refused");
        assert_eq!(palette_export_path_in("/state", "/home/u"), std::path::PathBuf::from("/state/astralia/palette"));
        assert_eq!(
            palette_export_path_in("", "/home/u"),
            std::path::PathBuf::from("/home/u/.local/state/astralia/palette")
        );
        assert_eq!(palette_export_path_in("relative", ""), std::path::PathBuf::new());
    }
}
