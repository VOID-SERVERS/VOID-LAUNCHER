//! Цветовая палитра интерфейса: тема (тёмная/светлая) и акцентный цвет. Чистые функции, проверяются тестами.

#[derive(Debug, Clone, PartialEq)]
pub struct Palette {
    pub bg: String,
    pub panel: String,
    pub panel2: String,
    pub line: String,
    pub text: String,
    pub muted: String,
    pub sel: String,
    pub accent: String,
    pub accent2: String,
    pub accent_light: String,
}

/// Акцент по умолчанию совпадает с основными кнопками сайта: светло-серый, без хроматических заливок.
pub const DEFAULT_ACCENT: &str = "#e6e6e6";
/// Прежний акцент по умолчанию (фиолетовый): у тех, кто его не менял, он сохранён в настройках и заменяется новым.
const LEGACY_ACCENT: &str = "#7c5cff";

pub fn parse_hex(s: &str) -> Option<[u8; 3]> {
    let h = s.trim().strip_prefix('#')?;
    if h.len() != 6 || !h.is_ascii() {
        return None;
    }
    let v = u32::from_str_radix(h, 16).ok()?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

pub fn to_hex(c: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

/// Смешивает `a` и `b`: доля `a` равна `t` (0..=1).
pub fn mix(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0);
    let m = |x: u8, y: u8| (f32::from(x) * t + f32::from(y) * (1.0 - t)).round() as u8;
    [m(a[0], b[0]), m(a[1], b[1]), m(a[2], b[2])]
}

/// Нормализует пользовательский акцент: неверный ввод заменяется цветом по умолчанию.
pub fn normalize_accent(s: &str) -> String {
    match parse_hex(s).map(to_hex) {
        Some(h) if h != LEGACY_ACCENT => h,
        _ => DEFAULT_ACCENT.to_string(),
    }
}

/// Яркость цвета по грани HSL-подобной оценки (0..1): нужна, чтобы выбрать читаемый акцент для светлой темы.
fn luma(c: [u8; 3]) -> f32 {
    (0.2126 * f32::from(c[0]) + 0.7152 * f32::from(c[1]) + 0.0722 * f32::from(c[2])) / 255.0
}

pub fn palette(dark: bool, accent: &str) -> Palette {
    let mut acc = parse_hex(&normalize_accent(accent)).unwrap();
    let c = |h: &str| parse_hex(h).unwrap();
    // на светлой теме почти белая заливка кнопок не видна: берём тёмный вариант
    if !dark && luma(acc) > 0.75 {
        acc = c("#26272a");
    }
    // тёмная тема повторяет сайт («Midnight command center»): почти чёрный холст и нейтральные серые
    let (bg, panel, panel2, line, text, muted) = if dark {
        ("#040506", "#07080a", "#111214", "#2a2b2d", "#f4f4f5", "#9c9c9d")
    } else {
        ("#f4f4f5", "#ffffff", "#ececee", "#d9d9dc", "#17181a", "#6b6c6e")
    };
    let sel = if dark { mix(acc, c(panel), 0.14) } else { mix(acc, [255, 255, 255], 0.14) };
    Palette {
        bg: bg.into(),
        panel: panel.into(),
        panel2: panel2.into(),
        line: line.into(),
        text: text.into(),
        muted: muted.into(),
        sel: to_hex(sel),
        accent: to_hex(acc),
        accent2: to_hex(mix(acc, [255, 255, 255], 0.55)),
        accent_light: to_hex(mix(acc, [255, 255, 255], 0.80)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_roundtrip_and_validation() {
        assert_eq!(parse_hex("#63a1ff"), Some([0x63, 0xa1, 0xff]));
        assert_eq!(to_hex([0x63, 0xa1, 0xff]), "#63a1ff");
        for bad in ["", "7c5cff", "#7c5cf", "#7c5cfff", "#gggggg", "#ЫЫЫЫЫЫ", "#7c5c ff"] {
            assert_eq!(parse_hex(bad), None, "{bad}");
        }
        assert_eq!(parse_hex("  #ABCDEF "), Some([0xab, 0xcd, 0xef]));
    }

    #[test]
    fn mix_endpoints_and_clamping() {
        let a = [10, 20, 30];
        let b = [200, 100, 50];
        assert_eq!(mix(a, b, 1.0), a);
        assert_eq!(mix(a, b, 0.0), b);
        assert_eq!(mix(a, b, 2.0), a);
        assert_eq!(mix(a, b, -1.0), b);
        assert_eq!(mix([0, 0, 0], [255, 255, 255], 0.5), [128, 128, 128]);
    }

    #[test]
    fn invalid_accent_falls_back() {
        assert_eq!(normalize_accent("не цвет"), DEFAULT_ACCENT);
        assert_eq!(normalize_accent("#ABCDEF"), "#abcdef");
        assert_eq!(palette(true, "мусор").accent, DEFAULT_ACCENT);
    }

    #[test]
    fn dark_and_light_differ_and_follow_accent() {
        let d = palette(true, "#63a1ff");
        let l = palette(false, "#63a1ff");
        assert_eq!(d.bg, "#040506");
        assert_eq!(l.bg, "#f4f4f5");
        assert_ne!(d.text, l.text);
        let teal = palette(true, "#4fd1c5");
        assert_ne!(d.sel, teal.sel);
        assert_ne!(d.accent2, teal.accent2);
        assert_eq!(teal.accent, "#4fd1c5");
    }

    #[test]
    fn legacy_violet_default_becomes_the_site_gray() {
        assert_eq!(normalize_accent("#7c5cff"), DEFAULT_ACCENT);
        assert_eq!(palette(true, "#7c5cff").accent, DEFAULT_ACCENT);
    }

    #[test]
    fn light_theme_never_gets_a_near_white_accent() {
        assert_eq!(palette(false, DEFAULT_ACCENT).accent, "#26272a");
        assert_eq!(palette(true, DEFAULT_ACCENT).accent, DEFAULT_ACCENT);
    }
}
