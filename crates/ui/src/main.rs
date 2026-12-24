// Без этого Windows открывает рядом с окном лаунчера консоль. Отладочная сборка её сохраняет ради сообщений.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod palette;
mod content_state;
mod i18n;
mod game_state;
mod launcher_state;
mod sound;
mod ui_state;

// На Linux части рабочего стола (тема, трей, диалоги) могут создавать виджеты Qt, а им нужен QApplication:
// с QGuiApplication такая попытка аварийно завершает лаунчер
#[cfg(windows)]
use cxx_qt_lib::QGuiApplication as Application;
#[cfg(not(windows))]
use cxx_qt_lib_extras::QApplication as Application;
use cxx_qt_lib::{QQmlApplicationEngine, QUrl};

unsafe extern "C" {
    fn vrpg_theme_title_bars();
}

fn main() {
    let mut app = Application::new();
    // SAFETY: приложение уже создано, функция только подписывается на его события
    unsafe { vrpg_theme_title_bars() };
    i18n::install();
    i18n::set_language(&vrpg_core::config::Config::load().map(|c| c.ui.lang).unwrap_or_else(|_| "auto".into()));
    let mut engine = QQmlApplicationEngine::new();
    if let Some(engine) = engine.as_mut() {
        // SAFETY: движок живёт до конца main, а указатель на него нужен только для retranslate()
        unsafe { i18n::register_engine(&*engine as *const _ as *mut std::ffi::c_void) };
        engine.load(&QUrl::from("qrc:/qt/qml/org/voidservers/launcher/qml/main.qml"));
    }
    if let Some(app) = app.as_mut() {
        app.exec();
    }
}
