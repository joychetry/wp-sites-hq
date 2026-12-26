// SPDX-License-Identifier: GPL-3.0-or-later
//! The brand's colour is used as given for the band; words and chart lines get a
//! version dark enough to read on white.

pub const DEFAULT: &str = "#111111";
/// WCAG's contrast for text.
const READABLE: f64 = 4.5;

fn rgb(hex: &str) -> [f64; 3] {
    let p = |i: usize| {
        hex.get(i..i + 2)
            .and_then(|h| u8::from_str_radix(h, 16).ok())
            .map_or(17.0, f64::from)
    };
    [p(1), p(3), p(5)]
}

fn hex(c: [f64; 3]) -> String {
    let b = c.map(|v| v.round().clamp(0.0, 255.0) as u8);
    format!("#{:02x}{:02x}{:02x}", b[0], b[1], b[2])
}

/// `s` when it is "#rrggbb", else the default.
pub fn accent(s: &str) -> String {
    let ok = s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit());
    if ok { s.to_lowercase() } else { DEFAULT.into() }
}

/// Contrast against white, 1 to 21.
pub fn on_white(h: &str) -> f64 {
    let [r, g, b] = rgb(h).map(|v| {
        let v = v / 255.0;
        if v <= 0.03928 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    });
    1.05 / (0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05)
}

/// The same hue, darkened until it reads on white.
pub fn words(h: &str) -> String {
    let mut c = rgb(h);
    while on_white(&hex(c)) < READABLE {
        c = c.map(|v| v * 0.96);
    }
    hex(c)
}

/// Mixed into white, for charts. A colour near black gives a clear grey.
pub fn tint(h: &str) -> String {
    hex(rgb(&words(h)).map(|v| v * 0.26 + 255.0 * 0.74))
}

pub fn pale(h: &str) -> bool {
    on_white(h) < 1.6
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_colour_reads_as_words_and_a_good_one_is_left_alone() {
        assert_eq!(words("#2743b8"), "#2743b8");
        assert_eq!(words("#12100e"), "#12100e");
        assert_eq!(words("#f3ecd2"), "#797669", "as in the design");
        for step in 0..=16 {
            let v = (step * 255 / 16) as u8;
            for h in [
                format!("#{v:02x}{v:02x}{v:02x}"),
                format!("#ff{v:02x}00"),
                format!("#00{v:02x}ff"),
            ] {
                assert!(on_white(&words(&h)) >= 4.5, "{h}");
                // A day down is near black: a good day must never look like it.
                assert!(on_white(&tint(&h)) < 2.6, "{h}");
            }
        }
        assert!(pale("#ffffff") && !pale("#2743b8"));
    }

    #[test]
    fn a_broken_colour_becomes_the_default() {
        for bad in ["", "blue", "#12", "#gggggg", "#1234567", "#12345é"] {
            assert_eq!(accent(bad), DEFAULT, "{bad}");
        }
        assert_eq!(accent("#1F6FEB"), "#1f6feb");
    }
}
