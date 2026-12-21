//! Состояние привязки устройства для QML. Сетевые операции идут в фоновых потоках, результаты возвращаются в поток Qt.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use vrpg_core::api::{PanelClient, PanelError};
use vrpg_core::config::Config;
use vrpg_core::link::CallbackServer;
use vrpg_core::store::{OsTokenStore, TokenStore};

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qml_singleton]
        /// Устройство привязано к аккаунту (токен есть и панель его не отвергла).
        #[qproperty(bool, linked)]
        /// Идёт привязка: открыт браузер, ждём подтверждения.
        #[qproperty(bool, waiting)]
        /// SteamID привязанного аккаунта (пусто, пока неизвестен).
        #[qproperty(QString, steam_id, cxx_name = "steamId")]
        /// Ссылка на страницу привязки (для кнопки «Скопировать ссылку»).
        #[qproperty(QString, link_url, cxx_name = "linkUrl")]
        /// Текст ошибки для показа пользователю.
        #[qproperty(QString, error)]
        /// Сборки игрока в JSON (массив); пусто, пока список не получен.
        #[qproperty(QString, builds_json, cxx_name = "buildsJson")]
        /// Новости в JSON (массив).
        #[qproperty(QString, news_json, cxx_name = "newsJson")]
        /// Идёт обновление списка сборок и новостей.
        #[qproperty(bool, refreshing)]
        type Launcher = super::LauncherRust;

        #[qinvokable]
        fn refresh(self: Pin<&mut Launcher>);

        #[qinvokable]
        #[cxx_name = "startLink"]
        fn start_link(self: Pin<&mut Launcher>);

        #[qinvokable]
        #[cxx_name = "cancelLink"]
        fn cancel_link(self: Pin<&mut Launcher>);

        #[qinvokable]
        fn unlink(self: Pin<&mut Launcher>);
    }

    impl cxx_qt::Threading for Launcher {}
    impl cxx_qt::Initialize for Launcher {}
}

use core::pin::Pin;
use cxx_qt::{Initialize, Threading};
use cxx_qt_lib::QString;

#[derive(Default)]
pub struct LauncherRust {
    linked: bool,
    waiting: bool,
    steam_id: QString,
    link_url: QString,
    error: QString,
    builds_json: QString,
    news_json: QString,
    refreshing: bool,
}

/// Флаг отмены текущей привязки.
static CANCEL: Mutex<Option<Arc<AtomicBool>>> = Mutex::new(None);

const LINK_TIMEOUT: Duration = Duration::from_secs(300);

fn q(s: &str) -> QString {
    QString::from(s)
}

/// Преобразует ошибку в короткий текст для игрока.
fn user_message(e: &anyhow::Error) -> String {
    if let Some(pe) = e.downcast_ref::<PanelError>() {
        return pe.message.clone();
    }
    format!("{e:#}")
}

/// Полный путь привязки в фоновом потоке: страница на сайте, ожидание кода, обмен, сохранение токена.
fn run_link(qt: cxx_qt::CxxQtThread<qobject::Launcher>, cancel: Arc<AtomicBool>) -> anyhow::Result<()> {
    let cfg = Config::load()?;
    let client = PanelClient::new(&cfg.panel_url()?)?;
    let server = CallbackServer::start()?;
    let url = server.link_url(client.base());
    let shown = url.clone();
    let _ = qt.queue(move |mut o| o.as_mut().set_link_url(q(&shown)));
    // VRPG_NO_BROWSER нужна автотестам: ссылку забирают из журнала, браузер не открываем
    if std::env::var_os("VRPG_NO_BROWSER").is_none() && webbrowser::open(&url).is_err() {
        let _ = qt.queue(|mut o| o.as_mut().set_error(q("Браузер не открылся: скопируйте ссылку и откройте её вручную")));
    }
    let code = server.wait_for_code_cancellable(LINK_TIMEOUT, &cancel)?;
    let linked = client.exchange(&code, &vrpg_core::device_name())?;
    OsTokenStore::new()?.save(&linked.token)?;
    let steam = linked.steam_id.clone();
    let _ = qt.queue(move |mut o| {
        o.as_mut().set_steam_id(q(&steam));
        o.as_mut().set_error(q(""));
        o.as_mut().set_linked(true);
        o.as_mut().refresh();
    });
    Ok(())
}

/// Загружает сборки и новости и отдаёт их в поток Qt. Сеть недоступна — остаются прежние данные.
fn fetch_lists(qt: cxx_qt::CxxQtThread<qobject::Launcher>) {
    std::thread::spawn(move || {
        let result = (|| -> anyhow::Result<(String, String)> {
            let token = OsTokenStore::new()?.load()?.ok_or_else(|| anyhow::anyhow!("устройство не привязано"))?;
            let client = PanelClient::new(&Config::load()?.panel_url()?)?;
            let builds = client.builds(&token)?;
            let news = client.news(&token, 10).unwrap_or_default();
            Ok((serde_json::to_string(&builds)?, serde_json::to_string(&news)?))
        })();
        let _ = qt.queue(move |mut o| {
            o.as_mut().set_refreshing(false);
            match result {
                Ok((b, n)) => {
                    o.as_mut().set_builds_json(q(&b));
                    o.as_mut().set_news_json(q(&n));
                }
                Err(e) => {
                    if e.downcast_ref::<PanelError>().is_some_and(|p| p.status == 401) {
                        if let Ok(store) = OsTokenStore::new() {
                            let _ = store.clear();
                        }
                        o.as_mut().set_error(q("Устройство отвязано на сайте. Привяжите его снова"));
                        o.as_mut().set_linked(false);
                    }
                }
            }
        });
    });
}

impl qobject::Launcher {
    pub fn refresh(mut self: Pin<&mut Self>) {
        if *self.refreshing() || !*self.linked() {
            return;
        }
        self.as_mut().set_refreshing(true);
        fetch_lists(self.qt_thread());
    }

    pub fn start_link(mut self: Pin<&mut Self>) {
        if *self.waiting() {
            return;
        }
        self.as_mut().set_error(q(""));
        self.as_mut().set_link_url(q(""));
        self.as_mut().set_waiting(true);
        let cancel = Arc::new(AtomicBool::new(false));
        *CANCEL.lock().unwrap() = Some(cancel.clone());
        let qt = self.qt_thread();
        std::thread::spawn(move || {
            let result = run_link(qt.clone(), cancel.clone());
            let cancelled = cancel.load(Ordering::Relaxed);
            let _ = qt.queue(move |mut o| {
                o.as_mut().set_waiting(false);
                if let Err(e) = result {
                    if !cancelled {
                        o.as_mut().set_error(q(&user_message(&e)));
                    }
                }
            });
        });
    }

    pub fn cancel_link(self: Pin<&mut Self>) {
        if let Some(c) = CANCEL.lock().unwrap().as_ref() {
            c.store(true, Ordering::Relaxed);
        }
    }

    pub fn unlink(mut self: Pin<&mut Self>) {
        if let Ok(store) = OsTokenStore::new() {
            let _ = store.clear();
        }
        self.as_mut().set_steam_id(q(""));
        self.as_mut().set_linked(false);
    }
}

impl Initialize for qobject::Launcher {
    fn initialize(mut self: Pin<&mut Self>) {
        // Токен есть — считаем устройство привязанным сразу (запуск без ожидания сети),
        // а в фоне уточняем аккаунт и убеждаемся, что устройство не отвязано на сайте.
        let Some(token) = OsTokenStore::new().ok().and_then(|s| s.load().ok().flatten()) else {
            return;
        };
        self.as_mut().set_linked(true);
        self.as_mut().refresh();
        let qt = self.qt_thread();
        std::thread::spawn(move || {
            let Ok(url) = Config::load().and_then(|c| c.panel_url()) else { return };
            let Ok(client) = PanelClient::new(&url) else { return };
            match client.me(&token) {
                Ok(me) => {
                    let _ = qt.queue(move |mut o| o.as_mut().set_steam_id(q(&me.steam_id)));
                }
                Err(e) if e.downcast_ref::<PanelError>().is_some_and(|p| p.status == 401) => {
                    if let Ok(store) = OsTokenStore::new() {
                        let _ = store.clear();
                    }
                    let _ = qt.queue(|mut o| {
                        o.as_mut().set_error(q("Устройство отвязано на сайте. Привяжите его снова"));
                        o.as_mut().set_linked(false);
                    });
                }
                Err(_) => {} // сети нет: остаёмся привязанными
            }
        });
    }
}
