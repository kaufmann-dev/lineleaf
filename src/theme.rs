//! Design tokens, fonts and colours: flat monochrome dark chrome, shared with the other desktop
//! apps of the family.

use std::sync::Arc;

use egui::{
    Color32, CornerRadius, FontData, FontDefinitions, FontFamily, Shadow, Stroke, TextStyle,
};

// Layered dark surfaces (flat, zero drop shadows).
pub const CANVAS: Color32 = Color32::BLACK;
pub const WELL: Color32 = Color32::from_rgb(13, 15, 19);
pub const BACKGROUND: Color32 = Color32::from_rgb(19, 22, 27);
pub const RAISED: Color32 = Color32::from_rgb(26, 30, 37);
pub const CONTROL: Color32 = Color32::from_rgb(35, 40, 50);
pub const HOVERED: Color32 = Color32::from_rgb(45, 51, 64);
pub const SELECTED: Color32 = Color32::from_rgb(52, 60, 75);

// Hairline borders and keyboard focus indicator.
pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(34, 39, 49);
pub const BORDER: Color32 = Color32::from_rgb(50, 57, 70);
pub const BORDER_STRONG: Color32 = Color32::from_rgb(82, 92, 112);
pub const FOCUS: Color32 = Color32::from_rgb(220, 226, 238);

// Typography luminance ramp (WCAG AA+ on BACKGROUND and RAISED).
pub const TEXT: Color32 = Color32::from_rgb(236, 238, 242);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(183, 190, 203);
pub const MUTED: Color32 = Color32::from_rgb(143, 151, 166);

// Semantic status accents (always paired with text or icons).
pub const WARNING: Color32 = Color32::from_rgb(234, 179, 80);
pub const WARNING_BG: Color32 = Color32::from_rgb(44, 36, 23);
pub const WARNING_BORDER: Color32 = Color32::from_rgb(92, 74, 38);
pub const ERROR: Color32 = Color32::from_rgb(239, 108, 108);
pub const ERROR_BG: Color32 = Color32::from_rgb(48, 27, 30);
pub const ERROR_BORDER: Color32 = Color32::from_rgb(104, 48, 52);
pub const SUCCESS: Color32 = Color32::from_rgb(104, 204, 148);
pub const SUCCESS_BG: Color32 = Color32::from_rgb(24, 44, 34);
pub const SUCCESS_BORDER: Color32 = Color32::from_rgb(46, 92, 68);

// Document accents: links, search matches and the logo's colours.
pub const LINK: Color32 = Color32::from_rgb(86, 196, 222);
pub const MARK: Color32 = Color32::from_rgb(240, 192, 90);
pub const ON_MARK: Color32 = Color32::from_rgb(11, 12, 16);
pub const AMBER: Color32 = Color32::from_rgb(0xfb, 0xbf, 0x24);
pub const BONE: Color32 = Color32::from_rgb(0xf8, 0xfa, 0xfc);
pub const CYAN: Color32 = Color32::from_rgb(0x38, 0xbd, 0xf8);
pub const CYAN_DARK: Color32 = Color32::from_rgb(0x03, 0x69, 0xa1);
pub const OUTLINE: Color32 = Color32::from_rgb(0x21, 0x26, 0x32);

// Spacing and corner radii.
pub const SPACING_SM: f32 = 4.0;
pub const SPACING: f32 = 8.0;
pub const SPACING_LG: f32 = 12.0;
pub const RADIUS: f32 = 6.0;
pub const RADIUS_SM: f32 = 4.0;

// Markdown prose, in points.
pub const PROSE: f32 = 15.0;
pub const PROSE_WIDTH: f32 = 760.0;

/// The font family of semibold text: headings, strong text and table heads.
pub fn semibold() -> FontFamily {
    FontFamily::Name("semibold".into())
}

pub fn heading_size(level: u8) -> f32 {
    match level {
        1 => 30.0,
        2 => 23.0,
        3 => 18.0,
        _ => 16.0,
    }
}

/// An OKLCH colour in sRGB.
fn oklch(lightness: f32, chroma: f32, hue: f32) -> Color32 {
    let (sin, cos) = hue.to_radians().sin_cos();
    let (a, b) = (chroma * cos, chroma * sin);
    let l = lightness + 0.396_337_78 * a + 0.215_803_76 * b;
    let m = lightness - 0.105_561_346 * a - 0.063_854_17 * b;
    let s = lightness - 0.089_484_18 * a - 1.291_485_5 * b;
    let (l, m, s) = (l.powi(3), m.powi(3), s.powi(3));
    let linear = [
        4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s,
        -1.268_438 * l + 2.609_757_4 * m - 0.341_319_38 * s,
        -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s,
    ];
    let [r, g, b] = linear.map(|channel| {
        let channel = channel.clamp(0.0, 1.0);
        let encoded = if channel <= 0.003_130_8 {
            12.92 * channel
        } else {
            1.055 * channel.powf(1.0 / 2.4) - 0.055
        };
        (encoded * 255.0).round() as u8
    });
    Color32::from_rgb(r, g, b)
}

/// The fill and text colours of a choice chip, by its hue number.
pub fn choice_colors(hue: u32) -> (Color32, Color32) {
    const HUES: [f32; 6] = [255.0, 215.0, 290.0, 325.0, 75.0, 112.0];
    let hue = HUES[hue as usize % HUES.len()];
    (oklch(0.33, 0.055, hue), oklch(0.9, 0.06, hue))
}

/// List items share the first hue's look without a hue of their own.
pub fn chip_colors() -> (Color32, Color32) {
    (CONTROL, TEXT_SECONDARY)
}

pub fn apply(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::empty();
    for (name, family, data) in [
        (
            "Inter",
            FontFamily::Proportional,
            &include_bytes!("../assets/fonts/Inter.ttf")[..],
        ),
        (
            "JetBrains Mono",
            FontFamily::Monospace,
            &include_bytes!("../assets/fonts/JetBrainsMono.ttf")[..],
        ),
        (
            "Inter SemiBold",
            semibold(),
            &include_bytes!("../assets/fonts/Inter-SemiBold.ttf")[..],
        ),
    ] {
        fonts
            .font_data
            .insert(name.into(), Arc::new(FontData::from_static(data)));
        fonts.families.insert(family, vec![name.into()]);
    }
    // Characters a family lacks, such as box drawing in prose, come from the other font.
    for (family, fallback) in [
        (FontFamily::Proportional, "JetBrains Mono"),
        (FontFamily::Monospace, "Inter"),
        (semibold(), "Inter"),
    ] {
        if let Some(names) = fonts.families.get_mut(&family) {
            names.push(fallback.into());
        }
    }
    ctx.set_fonts(fonts);
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|style| {
        style.animation_time = 0.0;
        for (text_style, size) in [
            (TextStyle::Heading, 15.5),
            (TextStyle::Body, 12.5),
            (TextStyle::Button, 12.5),
            (TextStyle::Small, 11.0),
            (TextStyle::Monospace, 11.5),
        ] {
            if let Some(font) = style.text_styles.get_mut(&text_style) {
                font.size = size;
            }
        }
        style.spacing.item_spacing = egui::vec2(SPACING, SPACING);
        style.spacing.button_padding = egui::vec2(10.0, 5.0);
        style.spacing.interact_size.y = 28.0;
        style.spacing.slider_width = 160.0;
        style.spacing.slider_rail_height = 5.0;
        style.interaction.selectable_labels = false;

        let radius = CornerRadius::same(RADIUS as u8);
        let visuals = &mut style.visuals;
        visuals.panel_fill = BACKGROUND;
        visuals.window_fill = RAISED;
        visuals.window_stroke = Stroke::new(1.0, BORDER);
        visuals.window_shadow = Shadow::NONE;
        visuals.popup_shadow = Shadow::NONE;
        visuals.window_corner_radius = radius;
        visuals.menu_corner_radius = radius;
        visuals.extreme_bg_color = WELL;
        visuals.faint_bg_color = RAISED;
        visuals.override_text_color = Some(TEXT);
        visuals.weak_text_color = Some(MUTED);
        visuals.hyperlink_color = LINK;
        visuals.selection.bg_fill = SELECTED;
        visuals.selection.stroke = Stroke::new(1.0, BORDER_STRONG);
        visuals.slider_trailing_fill = true;
        visuals.text_cursor.stroke = Stroke::new(2.0, TEXT);

        let widgets = &mut visuals.widgets;
        for (state, fill, border, fg) in [
            (&mut widgets.noninteractive, BACKGROUND, BORDER_SUBTLE, TEXT),
            (&mut widgets.inactive, CONTROL, BORDER_SUBTLE, TEXT),
            (&mut widgets.hovered, HOVERED, BORDER, TEXT),
            (&mut widgets.active, SELECTED, BORDER_STRONG, TEXT),
            (&mut widgets.open, HOVERED, BORDER_STRONG, TEXT),
        ] {
            state.bg_fill = fill;
            state.weak_bg_fill = fill;
            state.bg_stroke = Stroke::new(1.0, border);
            state.fg_stroke = Stroke::new(1.0, fg);
            state.corner_radius = radius;
            state.expansion = 0.0;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choice_colors_match_the_web_terminal_tokens() {
        // oklch(0.33 0.055 255) and oklch(0.9 0.06 255); browsers clip colours outside sRGB.
        let (fill, text) = choice_colors(0);
        let close = |a: Color32, b: [u8; 3]| {
            a.r().abs_diff(b[0]) <= 2 && a.g().abs_diff(b[1]) <= 2 && a.b().abs_diff(b[2]) <= 2
        };
        assert!(close(fill, [33, 54, 81]), "{fill:?}");
        assert!(close(text, [196, 225, 255]), "{text:?}");
        let (fill, text) = choice_colors(4);
        assert!(close(fill, [70, 49, 17]), "{fill:?}");
        assert!(close(text, [246, 217, 178]), "{text:?}");
    }
}
