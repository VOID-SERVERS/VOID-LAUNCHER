use cxx_qt_build::{CxxQtBuilder, QResource, QResources, QmlModule};

fn main() {
    CxxQtBuilder::new_qml_module(QmlModule::new("org.voidservers.launcher").qml_files([
        "qml/main.qml",
        "qml/Icon.qml",
        "qml/TitleBar.qml",
        "qml/Sidebar.qml",
        "qml/NavItem.qml",
        "qml/HomePage.qml",
        "qml/SettingsPage.qml",
    ]))
    .qrc_resources([
        "assets/void-logo.svg",
        "assets/icons/home.svg",
        "assets/icons/gear.svg",
        "assets/icons/refresh.svg",
        "assets/icons/chevron.svg",
    ])
    // Стиль Basic: единственный, где можно полностью менять вид элементов.
    .qrc_resources(QResources::new().resource(QResource::new().prefix("/").file("qtquickcontrols2.conf")))
    .files(["src/ui_state.rs"])
    .build();
}
