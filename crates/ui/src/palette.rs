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

pub const DEFAULT_ACCENT: &str = "#7c5cff";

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
    parse_hex(s).map(to_hex).unwrap_or_else(|| DEFAULT_ACCENT.to_string())
}

pub fn palette(dark: bool, accent: &str) -> Palette {
    let acc = parse_hex(accent).unwrap_or_else(|| parse_hex(DEFAULT_ACCENT).unwrap());
    let c = |h: &str| parse_hex(h).unwrap();
    let (bg, panel, panel2, line, text, muted) = if dark {
        ("#0e0f14", "#161823", "#1d2030", "#2a2e44", "#e8eaf3", "#8b90a8")
    } else {
        ("#f3f4fa", "#ffffff", "#eceef7", "#d9dcea", "#1b1d2a", "#6a6f88")
    };
    let sel = if dark { mix(acc, c(panel), 0.22) } else { mix(acc, [255, 255, 255], 0.14) };
    Palette {
        bg: bg.into(),
        panel: panel.into(),
        panel2: panel2.into(),
        line: line.into(),
        text: text.into(),
        muted: muted.into(),
        sel: to_hex(sel),
        accent: to_hex(acc),
        accent2: to_hex(mix(acc, c("#5b8cff"), 0.70)),
        accent_light: to_hex(mix(acc, c("#4fd1c5"), 0.55)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_roundtrip_and_validation() {
        assert_eq!(parse_hex("#7c5cff"), Some([0x7c, 0x5c, 0xff]));
        assert_eq!(to_hex([0x7c, 0x5c, 0xff]), "#7c5cff");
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
        let d = palette(true, "#7c5cff");
        let l = palette(false, "#7c5cff");
        assert_eq!(d.bg, "#0e0f14");
        assert_eq!(l.bg, "#f3f4fa");
        assert_ne!(d.text, l.text);
        let teal = palette(true, "#4fd1c5");
        assert_ne!(d.sel, teal.sel);
        assert_ne!(d.accent2, teal.accent2);
        assert_eq!(teal.accent, "#4fd1c5");
    }
}
