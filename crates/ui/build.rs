use cxx_qt_build::{CxxQtBuilder, QmlModule};

fn main() {
    CxxQtBuilder::new_qml_module(QmlModule::new("org.voidservers.launcher").qml_file("qml/main.qml"))
        .files(["src/backend.rs"])
        .build();
}
