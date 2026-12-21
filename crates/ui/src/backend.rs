//! Мост между QML и ядром лаунчера (`vrpg-core`).

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(QString, version)]
        #[qproperty(QString, steam_id)]
        type Backend = super::BackendRust;
    }

    impl cxx_qt::Initialize for Backend {}
}

use core::pin::Pin;
use cxx_qt::Initialize;
use cxx_qt_lib::QString;

pub struct BackendRust {
    version: QString,
    steam_id: QString,
}

impl Default for BackendRust {
    fn default() -> Self {
        Self { version: QString::from(env!("CARGO_PKG_VERSION")), steam_id: QString::from("") }
    }
}

impl Initialize for qobject::Backend {
    fn initialize(self: Pin<&mut Self>) {
        let id = vrpg_core::steam::active_steam_id().map(|v| v.to_string()).unwrap_or_default();
        self.set_steam_id(QString::from(id.as_str()));
    }
}
