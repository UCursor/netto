/// Single source of truth for Netto's true OLED dark palette (mirrored in Chromium
/// `ref_color_mixer.cc` and `onboarding/` CSS).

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
    pub cobalt_primary: Rgb,
    pub cobalt_light: Rgb,
}

impl OledPalette {
    pub const DEFAULT: Self = Self {
        canvas: Rgb(0x00, 0x00, 0x00),
        surface: Rgb(0x08, 0x08, 0x0C),
        elevated: Rgb(0x11, 0x12, 0x1A),
        hover: Rgb(0x17, 0x19, 0x24),
        border: Rgb(0x1F, 0x21, 0x2E),
        text_primary: Rgb(0xF3, 0xF4, 0xF8),
        text_muted: Rgb(0x94, 0x9B, 0xB3),
        cobalt_primary: Rgb(0x3B, 0x4F, 0xE4),
        cobalt_light: Rgb(0x70, 0x87, 0xFF),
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
        assert!(contrast_ratio(p.cobalt_light, p.canvas) >= 5.0);
    }
}
