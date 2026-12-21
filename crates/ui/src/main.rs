mod palette;
mod content_state;
mod game_state;
mod launcher_state;
mod ui_state;

use cxx_qt_lib::{QGuiApplication, QQmlApplicationEngine, QUrl};

fn main() {
    let mut app = QGuiApplication::new();
    let mut engine = QQmlApplicationEngine::new();
    if let Some(engine) = engine.as_mut() {
        engine.load(&QUrl::from("qrc:/qt/qml/org/voidservers/launcher/qml/main.qml"));
    }
    if let Some(app) = app.as_mut() {
        app.exec();
    }
}
