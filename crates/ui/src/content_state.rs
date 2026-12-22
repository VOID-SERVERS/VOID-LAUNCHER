//! Установка контента (моды, ресурспаки, шейдеры) из Modrinth для QML.
//! Порядок как в Prism: сначала собрать список с зависимостями и показать, скачивать только после подтверждения.

use std::collections::HashSet;
use vrpg_core::api::Build;
use vrpg_core::config::Config;
use vrpg_core::modrinth::{self, Kind, Modrinth, Planned};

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
        /// Результаты поиска (JSON-массив).
        #[qproperty(QString, results)]
        #[qproperty(bool, searching)]
        /// План установки (JSON-массив): выбранный проект и зависимости.
        #[qproperty(QString, plan)]
        #[qproperty(bool, resolving)]
        /// Установленный контент выбранной сборки (JSON-массив).
        #[qproperty(QString, installed)]
        #[qproperty(bool, installing)]
        #[qproperty(f64, progress)]
        #[qproperty(QString, detail)]
        /// Ошибка простым языком.
        #[qproperty(QString, error)]
        /// Итог проверки обновлений без ошибки.
        #[qproperty(QString, notice)]
        type Content = super::ContentRust;

        #[qinvokable]
        fn search(self: Pin<&mut Content>, build_json: &QString, kind: &QString, query: &QString, offset: i32);

        #[qinvokable]
        fn resolve(self: Pin<&mut Content>, build_json: &QString, kind: &QString, project_id: &QString);

        #[qinvokable]
        #[cxx_name = "installPlan"]
        fn install_plan(self: Pin<&mut Content>, build_json: &QString);

        #[qinvokable]
        #[cxx_name = "clearPlan"]
        fn clear_plan(self: Pin<&mut Content>);

        #[qinvokable]
        fn reload(self: Pin<&mut Content>, build_json: &QString);

        /// Включить или выключить установленный проект.
        #[qinvokable]
        #[cxx_name = "setEnabled"]
        fn set_enabled(self: Pin<&mut Content>, build_json: &QString, project_id: &QString, enabled: bool);

        /// Найти обновления установленного; найденное попадает в `plan` на подтверждение.
        #[qinvokable]
        #[cxx_name = "checkUpdates"]
        fn check_updates(self: Pin<&mut Content>, build_json: &QString);

        #[qinvokable]
        fn remove(self: Pin<&mut Content>, build_json: &QString, project_id: &QString);
    }

    impl cxx_qt::Threading for Content {}
}

use core::pin::Pin;
use cxx_qt::Threading;
use cxx_qt_lib::QString;

type Qt = cxx_qt::CxxQtThread<qobject::Content>;

#[derive(Default)]
pub struct ContentRust {
    results: QString,
    searching: bool,
    plan: QString,
    resolving: bool,
    installed: QString,
    installing: bool,
    progress: f64,
    detail: QString,
    error: QString,
    notice: QString,
}

fn q(s: &str) -> QString {
    QString::from(s)
}

fn parse_build(json: &QString) -> Option<Build> {
    serde_json::from_str(&json.to_string()).ok()
}

fn root_of(b: &Build) -> Option<std::path::PathBuf> {
    Config::load().ok()?.build_dir(&b.slug).ok()
}

fn publish_installed(qt: &Qt, b: &Build) {
    let list = root_of(b).map(|r| modrinth::list_installed(&r)).unwrap_or_default();
    let json = serde_json::to_string(&list).unwrap_or_else(|_| "[]".into());
    let _ = qt.queue(move |mut o| o.as_mut().set_installed(q(&json)));
}

impl qobject::Content {
    pub fn search(mut self: Pin<&mut Self>, build_json: &QString, kind: &QString, query: &QString, offset: i32) {
        let (Some(b), Some(kind)) = (parse_build(build_json), Kind::parse(&kind.to_string())) else { return };
        let query = query.to_string();
        self.as_mut().set_searching(true);
        self.as_mut().set_error(q(""));
        let qt = self.qt_thread();
        std::thread::spawn(move || {
            let r = Modrinth::new().and_then(|m| {
                let mut hits = m.search(kind, &query, &b.mc_version, &b.loader, &b.rules.banned_mods, offset.max(0) as u32)?;
                m.cache_icons(&mut hits, &Config::dir()?.join("cache").join("icons"));
                Ok(hits)
            });
            let _ = qt.queue(move |mut o| {
                o.as_mut().set_searching(false);
                match r {
                    Ok(hits) => o.as_mut().set_results(q(&serde_json::to_string(&hits).unwrap_or_else(|_| "[]".into()))),
                    Err(e) => o.as_mut().set_error(q(&format!("{e:#}"))),
                }
            });
        });
    }

    pub fn resolve(mut self: Pin<&mut Self>, build_json: &QString, kind: &QString, project_id: &QString) {
        let (Some(b), Some(kind)) = (parse_build(build_json), Kind::parse(&kind.to_string())) else { return };
        let pid = project_id.to_string();
        self.as_mut().set_resolving(true);
        self.as_mut().set_error(q(""));
        self.as_mut().set_plan(q(""));
        self.as_mut().set_notice(q(""));
        let qt = self.qt_thread();
        std::thread::spawn(move || {
            let have: HashSet<String> = root_of(&b).map(|r| modrinth::list_installed(&r)).unwrap_or_default().into_iter().map(|i| i.project_id).collect();
            let r = Modrinth::new().and_then(|m| m.resolve(kind, &pid, &b.mc_version, &b.loader, &have, &b.rules.banned_mods));
            let _ = qt.queue(move |mut o| {
                o.as_mut().set_resolving(false);
                match r {
                    Ok(plan) => o.as_mut().set_plan(q(&serde_json::to_string(&plan).unwrap_or_default())),
                    Err(e) => o.as_mut().set_error(q(&format!("{e:#}"))),
                }
            });
        });
    }

    pub fn install_plan(mut self: Pin<&mut Self>, build_json: &QString) {
        let Some(b) = parse_build(build_json) else { return };
        let Ok(plan) = serde_json::from_str::<Vec<Planned>>(&self.as_ref().plan().to_string()) else { return };
        if plan.is_empty() || *self.as_ref().installing() {
            return;
        }
        self.as_mut().set_installing(true);
        self.as_mut().set_progress(0.0);
        self.as_mut().set_error(q(""));
        let qt = self.qt_thread();
        std::thread::spawn(move || {
            let r = (|| -> anyhow::Result<()> {
                let root = root_of(&b).ok_or_else(|| anyhow::anyhow!("не найдена папка сборки"))?;
                let m = Modrinth::new()?;
                let qt2 = qt.clone();
                m.install(&root, &plan, &mut |done, total, name| {
                    let p = if total == 0 { 1.0 } else { done as f64 / total as f64 };
                    let name = name.to_string();
                    let _ = qt2.queue(move |mut o| {
                        o.as_mut().set_progress(p);
                        o.as_mut().set_detail(q(&name));
                    });
                })
            })();
            publish_installed(&qt, &b);
            let _ = qt.queue(move |mut o| {
                o.as_mut().set_installing(false);
                match r {
                    Ok(()) => o.as_mut().set_plan(q("")),
                    Err(e) => o.as_mut().set_error(q(&format!("{e:#}"))),
                }
            });
        });
    }

    pub fn clear_plan(mut self: Pin<&mut Self>) {
        self.as_mut().set_plan(q(""));
        self.as_mut().set_error(q(""));
    }

    pub fn reload(self: Pin<&mut Self>, build_json: &QString) {
        if let Some(b) = parse_build(build_json) {
            publish_installed(&self.qt_thread(), &b);
        }
    }

    pub fn set_enabled(mut self: Pin<&mut Self>, build_json: &QString, project_id: &QString, enabled: bool) {
        let Some(b) = parse_build(build_json) else { return };
        if let Some(root) = root_of(&b) {
            if let Err(e) = modrinth::set_enabled(&root, &project_id.to_string(), enabled) {
                self.as_mut().set_error(q(&format!("{e:#}")));
            }
        }
        publish_installed(&self.qt_thread(), &b);
    }

    pub fn check_updates(mut self: Pin<&mut Self>, build_json: &QString) {
        let Some(b) = parse_build(build_json) else { return };
        self.as_mut().set_resolving(true);
        self.as_mut().set_error(q(""));
        self.as_mut().set_plan(q(""));
        let qt = self.qt_thread();
        std::thread::spawn(move || {
            let have = root_of(&b).map(|r| modrinth::list_installed(&r)).unwrap_or_default();
            let r = Modrinth::new().and_then(|m| m.updates(&have, &b.mc_version, &b.loader, &b.rules.banned_mods));
            let _ = qt.queue(move |mut o| {
                o.as_mut().set_resolving(false);
                match r {
                    Ok(plan) if plan.is_empty() => o.as_mut().set_notice(q("Обновлений нет")),
                    Ok(plan) => o.as_mut().set_plan(q(&serde_json::to_string(&plan).unwrap_or_default())),
                    Err(e) => o.as_mut().set_error(q(&format!("{e:#}"))),
                }
            });
        });
    }

    pub fn remove(self: Pin<&mut Self>, build_json: &QString, project_id: &QString) {
        let Some(b) = parse_build(build_json) else { return };
        if let Some(root) = root_of(&b) {
            let _ = modrinth::uninstall(&root, &project_id.to_string());
        }
        publish_installed(&self.qt_thread(), &b);
    }
}
