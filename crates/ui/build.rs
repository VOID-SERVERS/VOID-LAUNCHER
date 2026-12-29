use cxx_qt_build::{CxxQtBuilder, QResource, QResources, QmlModule};

fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        // Значок и сведения о версии в exe
        embed_resource::compile("../../packaging/windows/app.rc", embed_resource::NONE).manifest_optional().unwrap();
    }
    println!("cargo:rerun-if-changed=src/translator.cpp");
    let builder = CxxQtBuilder::new_qml_module(QmlModule::new("org.voidservers.launcher").qml_files([
        "qml/main.qml",
        "qml/Icon.qml",
        "qml/Sidebar.qml",
        "qml/NavItem.qml",
        "qml/HomePage.qml",
        "qml/SettingsPage.qml",
        "qml/WelcomePage.qml",
        "qml/AppButton.qml",
        "qml/BuildPage.qml",
        "qml/ContentTab.qml",
        "qml/ContentDialog.qml",
        "qml/LogWindow.qml",
        "qml/Toggle.qml",
        "qml/Field.qml",
        "qml/ReportDialog.qml",
        "qml/RemoveDialog.qml",
        "qml/VersionBox.qml",
        "qml/ScrollText.qml",
        "qml/RoundedImage.qml",
    ]))
    .qrc_resources([
        "assets/void-logo.svg",
        "assets/icons/home.svg",
        "assets/icons/gear.svg",
        "assets/icons/refresh.svg",
        "assets/icons/chevron.svg",
        "assets/icons/lock.svg",
        "assets/icons/trash.svg",
        "assets/icons/copy.svg",
        "assets/icons/back.svg",
        "assets/icons/external.svg",
    ])
    // Стиль Basic: единственный, где можно полностью менять вид элементов.
    .qrc_resources(QResources::new().resource(QResource::new().prefix("/").file("qtquickcontrols2.conf")));

    // Сгенерированный из QML C++ содержит строки в UTF-8: MSVC без этого флага читает их в кодировке системы.
    // SAFETY: мы только добавляем флаг компилятора и не трогаем настройки, которые задаёт cxx-qt-build.
    let builder = unsafe {
        builder.cc_builder(|cc| {
            if cc.get_compiler().is_like_msvc() {
                cc.flag("/utf-8");
            }
            cc.file("src/translator.cpp");
            cc.file("src/window_theme.cpp");
        })
    };

    builder.files(["src/ui_state.rs", "src/launcher_state.rs", "src/game_state.rs", "src/content_state.rs"]).build();
}
