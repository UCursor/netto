/// Single source of truth for Netto's Pure Black OLED + White Hollow palette
/// and 12px squircle geometry (mirrored in Chromium `ref_color_mixer.cc`,
/// `frame_corner_radius.cc`, `onboarding/` CSS, and `sidepanel/`).

#[derive(Debug, Clone, Copy)]
pub struct Rgb(pub u8, pub u8, pub u8);

#[derive(Debug, Clone, Copy)]
pub struct OledPalette {
    pub canvas: Rgb,
    pub surface: Rgb,
    pub elevated: Rgb,
    pub hover: Rgb,
    pub border: Rgb,
    pub text_primary: Rgb,
    pub text_muted: Rgb,
    pub hollow_stroke: Rgb,
    pub accent_white: Rgb,
    pub corner_radius_px: u8,
}

impl OledPalette {
    pub const DEFAULT: Self = Self {
        canvas: Rgb(0x00, 0x00, 0x00),
        surface: Rgb(0x08, 0x08, 0x08),
        elevated: Rgb(0x11, 0x11, 0x11),
        hover: Rgb(0x1A, 0x1A, 0x1D),
        border: Rgb(0x26, 0x26, 0x29),
        text_primary: Rgb(0xF4, 0xF4, 0xF5),
        text_muted: Rgb(0x9A, 0x9A, 0xA2),
        hollow_stroke: Rgb(0xE4, 0xE4, 0xE7),
        accent_white: Rgb(0xFF, 0xFF, 0xFF),
        corner_radius_px: 12,
    };
}

fn linearize(channel: u8) -> f64 {
    let c = channel as f64 / 255.0;
    if c <= 0.03928 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn relative_luminance(rgb: Rgb) -> f64 {
    0.2126 * linearize(rgb.0) + 0.7152 * linearize(rgb.1) + 0.0722 * linearize(rgb.2)
}

/// WCAG 2.1 contrast ratio between two sRGB colors.
pub fn contrast_ratio(a: Rgb, b: Rgb) -> f64 {
    let la = relative_luminance(a);
    let lb = relative_luminance(b);
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oled_text_meets_wcag_aa() {
        let p = OledPalette::DEFAULT;
        assert!(contrast_ratio(p.text_primary, p.canvas) >= 15.0);
        assert!(contrast_ratio(p.text_primary, p.elevated) >= 12.0);
        assert!(contrast_ratio(p.text_muted, p.canvas) >= 6.0);
        assert!(contrast_ratio(p.text_muted, p.surface) >= 5.5);
        assert!(contrast_ratio(p.hollow_stroke, p.canvas) >= 12.0);
        assert!(contrast_ratio(p.accent_white, p.canvas) >= 20.0);
        assert_eq!(p.corner_radius_px, 12);
    }
}
