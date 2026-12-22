//! Системные звуки Windows (из текущей звуковой схемы, своих файлов нет).

#[cfg(windows)]
pub fn play(error: bool) {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn MessageBeep(kind: u32) -> i32;
    }
    const MB_ICONHAND: u32 = 0x10;
    const MB_ICONASTERISK: u32 = 0x40;
    // SAFETY: функция принимает только число и ничего не требует от вызывающего.
    unsafe {
        MessageBeep(if error { MB_ICONHAND } else { MB_ICONASTERISK });
    }
}

#[cfg(not(windows))]
pub fn play(_error: bool) {}
