//! Перевод интерфейса: таблица в `i18n/en.json`, подстановка делает C++-переводчик (`translator.cpp`).

use std::os::raw::{c_char, c_int};

unsafe extern "C" {
    fn vrpg_install_translations(json: *const c_char, len: c_int) -> bool;
    fn vrpg_set_language(lang: *const c_char);
    fn vrpg_register_engine(engine: *mut std::ffi::c_void);
}

const EN: &str = include_str!("../i18n/en.json");

/// Подключает таблицу переводов. Вызывать после создания приложения и до загрузки QML.
pub fn install() {
    // SAFETY: указатель и длина относятся к статической строке, C++ копирует данные.
    unsafe {
        vrpg_install_translations(EN.as_ptr() as *const c_char, EN.len() as c_int);
    }
}

/// Запоминает движок QML для обновления строк при смене языка.
///
/// # Safety
/// Указатель должен указывать на живой QQmlApplicationEngine (движок живёт до конца программы).
pub unsafe fn register_engine(engine: *mut std::ffi::c_void) {
    unsafe { vrpg_register_engine(engine) }
}

/// Выбирает язык: `ru`, `en` или `auto` (по системе).
pub fn set_language(lang: &str) {
    if let Ok(c) = std::ffi::CString::new(lang) {
        // SAFETY: строка живёт до конца вызова, C++ только читает её.
        unsafe { vrpg_set_language(c.as_ptr()) }
    }
}

#[cfg(test)]
mod tests {
    /// Все строки из qsTr("...") в QML должны иметь перевод: иначе английский интерфейс останется с русскими вставками.
    #[test]
    fn every_qml_string_has_a_translation() {
        let table: std::collections::HashMap<String, String> = serde_json::from_str(super::EN).unwrap();
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("qml");
        let mut missing = Vec::new();
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let text = std::fs::read_to_string(e.path()).unwrap();
            let mut rest = text.as_str();
            while let Some(i) = rest.find("qsTr(\"") {
                let s = &rest[i + 6..];
                let mut end = 0;
                let b = s.as_bytes();
                while end < b.len() && !(b[end] == b'"' && (end == 0 || b[end - 1] != b'\\')) {
                    end += 1;
                }
                let key = &s[..end];
                if !table.contains_key(key) {
                    missing.push(format!("{}: {key}", e.file_name().to_string_lossy()));
                }
                rest = &s[end..];
            }
        }
        assert!(missing.is_empty(), "нет перевода:\n{}", missing.join("\n"));
    }
}