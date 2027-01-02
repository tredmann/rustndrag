//! Die Farben, die von `gpui-component` abweichen: ein hellerer dunkler Modus, die
//! Auswahl und die schwebenden Leisten der Library.

use std::rc::Rc;

use gpui::{App, BoxShadow, Hsla, black, point, px, rgb};
use gpui_component::{ActiveTheme as _, Theme};

/// Farben der schwebenden Leisten. Sie hängen nicht an der Farbe der Kacheln, damit
/// sich eine Leiste auch über einer Kachel abhebt.
pub(super) struct BarColors {
    pub fill: Hsla,
    /// Linie, Trenner und die Fläche eines Symbols unter dem Zeiger.
    pub border: Hsla,
    pub field: Hsla,
    pub field_border: Hsla,
    /// Die Anzahl, leiser als der übrige Text.
    pub count: Hsla,
}

/// Statt `gpui_component::init`. Das dunkle Theme wird selbst ersetzt, nicht nur die
/// geltenden Farben: Jeder Wechsel des Modus lädt es neu.
pub(super) fn init(cx: &mut App) {
    gpui_component::init(cx);
    let mut dark = (*Theme::global(cx).dark_theme).clone();
    let colors = &mut dark.colors;
    colors.background = Some("#1e1e1e".into());
    colors.muted = Some("#2c2c2c".into());
    colors.border = Some("#363636".into());
    colors.input = Some("#454545".into());
    colors.muted_foreground = Some("#a8a8a8".into());
    // Beide gingen auf dem helleren Grund sonst unter.
    colors.switch = Some("#545454".into());
    colors.secondary_active = Some("#383838".into());
    let mode = Theme::global(cx).mode;
    Theme::update(cx, |theme| theme.dark_theme = Rc::new(dark));
    Theme::change(mode, None, cx);
}

/// Rahmen und Name eines ausgewählten Bildes und die Beschriftung am Mauszeiger. Weißer
/// Text bleibt darauf in beiden Modi lesbar.
pub(super) fn selected(cx: &App) -> Hsla {
    let color = if cx.theme().is_dark() {
        0x1f6fe5
    } else {
        0x0a5fd8
    };
    rgb(color).into()
}

pub(super) fn bar(cx: &App) -> BarColors {
    let theme = cx.theme();
    if theme.is_dark() {
        let border = rgb(0x6b6b6b).into();
        BarColors {
            fill: rgb(0x454545).into(),
            border,
            field: rgb(0x2c2c2c).into(),
            field_border: border,
            count: rgb(0xc8c8c8).into(),
        }
    } else {
        BarColors {
            fill: theme.muted,
            border: theme.switch,
            field: theme.background,
            field_border: theme.input,
            // `muted_foreground` ist auf der Leiste zu schwach.
            count: rgb(0x666666).into(),
        }
    }
}

/// Der Schatten unter allem, was über Bildern schwebt.
pub(super) fn floating_shadow() -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: black().opacity(0.4),
        offset: point(px(0.), px(6.)),
        blur_radius: px(20.),
        spread_radius: px(0.),
        inset: false,
    }]
}

#[cfg(test)]
mod tests {
    use gpui::{Rgba, TestAppContext, white};
    use gpui_component::ThemeMode;

    use super::*;

    fn hex(color: u32) -> Hsla {
        rgb(color).into()
    }

    /// Dieselbe Farbe bis auf Rundungsfehler der Umrechnung.
    #[track_caller]
    fn assert_color(actual: Hsla, expected: u32, name: &str) {
        let bytes = |color: Hsla| {
            let Rgba { r, g, b, a } = color.into();
            [r, g, b, a].map(|part| (part * 255.).round() as u8)
        };
        assert_eq!(bytes(actual), bytes(hex(expected)), "{name}");
    }

    /// Kontrast nach WCAG.
    fn contrast(a: Hsla, b: Hsla) -> f32 {
        let luminance = |color: Hsla| {
            let Rgba { r, g, b, .. } = color.into();
            let [r, g, b] = [r, g, b].map(|part| {
                if part <= 0.04045 {
                    part / 12.92
                } else {
                    ((part + 0.055) / 1.055).powf(2.4)
                }
            });
            0.2126 * r + 0.7152 * g + 0.0722 * b
        };
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[gpui::test]
    fn dark_colors_survive_every_change_of_mode(cx: &mut TestAppContext) {
        cx.update(|cx| {
            init(cx);
            for mode in [ThemeMode::Light, ThemeMode::Dark].repeat(2) {
                Theme::change(mode, None, cx);
                let theme = cx.theme();
                if !mode.is_dark() {
                    assert_color(theme.background, 0xffffff, "background");
                    assert_color(theme.muted, 0xf5f5f5, "muted");
                    assert_color(selected(cx), 0x0a5fd8, "selected");
                    continue;
                }
                for (color, expected, name) in [
                    (theme.background, 0x1e1e1e, "background"),
                    (theme.muted, 0x2c2c2c, "muted"),
                    (theme.border, 0x363636, "border"),
                    (theme.input, 0x454545, "input"),
                    (theme.muted_foreground, 0xa8a8a8, "muted_foreground"),
                    (theme.switch, 0x545454, "switch"),
                    (theme.secondary_active, 0x383838, "secondary_active"),
                    (selected(cx), 0x1f6fe5, "selected"),
                ] {
                    assert_color(color, expected, name);
                }
            }
        });
    }

    #[gpui::test]
    fn contrasts_are_as_specified(cx: &mut TestAppContext) {
        cx.update(|cx| {
            init(cx);
            for mode in [ThemeMode::Light, ThemeMode::Dark] {
                Theme::change(mode, None, cx);
                let (theme, bar) = (cx.theme(), bar(cx));
                assert!(contrast(bar.count, bar.fill) >= 4.5, "{mode:?}");
                assert!(contrast(theme.foreground, bar.fill) >= 7., "{mode:?}");
                assert!(contrast(white(), selected(cx)) >= 4.5, "{mode:?}");
                assert!(contrast(selected(cx), theme.background) >= 3., "{mode:?}");
                assert!(contrast(theme.muted_foreground, theme.background) >= 4.5);
                if mode.is_dark() {
                    assert!(bar.fill != theme.muted);
                    assert!(contrast(bar.border, theme.muted) >= 2.6);
                }
            }
        });
    }
}
