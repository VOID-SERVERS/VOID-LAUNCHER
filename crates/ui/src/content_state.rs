//! Установка контента (моды, ресурспаки, шейдеры) из Modrinth для QML.
//! Порядок как в Prism: сначала собрать список с зависимостями и показать, скачивать только после подтверждения.

use std::collections::HashSet;
use std::sync::atomic::{AtomicU64, Ordering};
use vrpg_core::api::Build;
use vrpg_core::config::Config;
use vrpg_core::content;
use vrpg_core::ids;
use vrpg_core::modrinth::{self, Filter, Kind, Modrinth, Planned};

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
        /// Всё содержимое сборки и своё (JSON-массив).
        #[qproperty(QString, items)]
        /// Сколько всего найдено на Modrinth.
        #[qproperty(i32, total)]
        /// Открытая страница проекта (JSON-объект) или пусто.
        #[qproperty(QString, page)]
        #[qproperty(bool, loading_page, cxx_name = "loadingPage")]
        #[qproperty(bool, installing)]
        #[qproperty(f64, progress)]
        #[qproperty(QString, detail)]
        /// Ошибка простым языком.
        #[qproperty(QString, error)]
        /// Итог проверки обновлений без ошибки.
        #[qproperty(QString, notice)]
        type Content = super::ContentRust;

        #[qinvokable]
        fn search(self: Pin<&mut Content>, build_json: &QString, kind: &QString, query: &QString, filter_json: &QString, offset: i32);

        #[qinvokable]
        #[cxx_name = "openProject"]
        fn open_project(self: Pin<&mut Content>, build_json: &QString, project_id: &QString);

        #[qinvokable]
        #[cxx_name = "closeProject"]
        fn close_project(self: Pin<&mut Content>);

        #[qinvokable]
        fn resolve(self: Pin<&mut Content>, build_json: &QString, kind: &QString, project_id: &QString, version_id: &QString);

        /// Список для нескольких выбранных сразу: `items_json` — массив `{kind, id}`.
        #[qinvokable]
        #[cxx_name = "resolveMany"]
        fn resolve_many(self: Pin<&mut Content>, build_json: &QString, items_json: &QString);

        #[qinvokable]
        #[cxx_name = "installPlan"]
        fn install_plan(self: Pin<&mut Content>, build_json: &QString);

        #[qinvokable]
        #[cxx_name = "clearPlan"]
        fn clear_plan(self: Pin<&mut Content>);

        #[qinvokable]
        fn reload(self: Pin<&mut Content>, build_json: &QString);

        /// Включить или выключить файл (в том числе из сборки, если она разрешает).
        #[qinvokable]
        #[cxx_name = "setFileEnabled"]
        fn set_file_enabled(self: Pin<&mut Content>, build_json: &QString, path: &QString, enabled: bool);

        /// Найти обновления установленного; найденное попадает в `plan` на подтверждение.
        #[qinvokable]
        #[cxx_name = "checkUpdates"]
        fn check_updates(self: Pin<&mut Content>, build_json: &QString);

        #[qinvokable]
        fn remove(self: Pin<&mut Content>, build_json: &QString, path: &QString);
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
    items: QString,
    total: i32,
    page: QString,
    loading_page: bool,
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

/// Номер последнего поиска: ответ на прежний отбрасывается.
static SEARCH: AtomicU64 = AtomicU64::new(0);
static PAGE: AtomicU64 = AtomicU64::new(0);

fn rules_of(b: &Build) -> vrpg_core::api::Rules {
    modrinth::with_user_areas(b.rules.clone())
}

/// Досчитывает, что за файлы лежат в сборке. Без сети остаётся то, что узнано раньше.
fn identify(root: &std::path::Path, m: &Modrinth) {
    let _ = ids::identify(root, m);
}

/// Что уже есть; перед этим узнаются новые файлы.
fn have_of(b: &Build, m: &Modrinth) -> HashSet<String> {
    let Some(root) = root_of(b) else { return HashSet::new() };
    identify(&root, m);
    ids::have_projects(&root)
}

/// Отмечает на странице, что закреплено сборкой и какие версии уже скачаны.
fn describe(page: &mut modrinth::Page, b: &Build, m: &Modrinth) -> anyhow::Result<()> {
    let Some(root) = root_of(b) else { return Ok(()) };
    identify(&root, m);
    let rules = rules_of(b);
    page.installed = ids::have_projects(&root).contains(&page.id);
    page.locked = content::locked_projects(&root, &rules).contains(&page.id);
    if !rules.allows_own(&page.project_type) {
        (page.banned, page.compatible) = (true, false);
    }
    let kind = Kind::parse(&page.project_type).unwrap_or(Kind::Mod);
    let known = ids::known(&root);
    let rows = content::list(&root, &rules);
    page.choices = m
        .versions(kind, &page.id, &b.mc_version, &b.loader)?
        .into_iter()
        .map(|v| {
            let path = known.iter().find(|(_, k)| k.version_id == v.id).map(|(p, _)| p.clone()).unwrap_or_default();
            let active = rows.iter().any(|r| r.enabled && r.path == path);
            modrinth::PageVersion { id: v.id, version: v.version_number, channel: v.version_type, date: v.date_published, path, active }
        })
        .collect();
    Ok(())
}

fn publish_installed(qt: &Qt, b: &Build) {
    let list = root_of(b).map(|r| content::list(&r, &rules_of(b))).unwrap_or_default();
    let json = serde_json::to_string(&list).unwrap_or_else(|_| "[]".into());
    let _ = qt.queue(move |mut o| o.as_mut().set_items(q(&json)));
}

/// В том числе зависимости: ресурспак может тянуть за собой мод.
fn allowed(b: &Build, plan: Vec<Planned>) -> anyhow::Result<Vec<Planned>> {
    if let Some(p) = plan.iter().find(|p| !b.rules.allows_own(p.kind.project_type())) {
        anyhow::bail!("«{}»: в этой сборке свой контент этого типа запрещён", p.title);
    }
    Ok(plan)
}

/// Подтверждать нечего, когда ставится один проект без зависимостей: он скачивается сразу.
fn publish_plan(qt: &Qt, build_json: String, r: anyhow::Result<Vec<Planned>>) {
    let _ = qt.queue(move |mut o| {
        o.as_mut().set_resolving(false);
        match r {
            Ok(plan) => {
                let single = plan.len() == 1 && !plan[0].dependency;
                o.as_mut().set_plan(q(&serde_json::to_string(&plan).unwrap_or_default()));
                if single {
                    o.install_plan(&q(&build_json));
                }
            }
            Err(e) => o.as_mut().set_error(q(&format!("{e:#}"))),
        }
    });
}

impl qobject::Content {
    pub fn search(mut self: Pin<&mut Self>, build_json: &QString, kind: &QString, query: &QString, filter_json: &QString, offset: i32) {
        let (Some(b), Some(kind)) = (parse_build(build_json), Kind::parse(&kind.to_string())) else { return };
        let query = query.to_string();
        let filter: Filter = serde_json::from_str(&filter_json.to_string()).unwrap_or_default();
        let offset = offset.max(0) as u32;
        let seq = SEARCH.fetch_add(1, Ordering::SeqCst) + 1;
        self.as_mut().set_searching(true);
        self.as_mut().set_error(q(""));
        // при новом отборе прежний список не должен выдавать себя за ответ
        let previous = if offset > 0 { self.as_ref().results().to_string() } else { String::new() };
        if offset == 0 {
            self.as_mut().set_results(q("[]"));
            self.as_mut().set_total(0);
        }
        let qt = self.qt_thread();
        std::thread::spawn(move || {
            let publish = |hits: &[modrinth::Hit], total: u64, done: bool| {
                let mut all: Vec<modrinth::Hit> = serde_json::from_str(&previous).unwrap_or_default();
                all.extend_from_slice(hits);
                let json = serde_json::to_string(&all).unwrap_or_else(|_| "[]".into());
                let _ = qt.queue(move |mut o| {
                    if SEARCH.load(Ordering::SeqCst) != seq {
                        return;
                    }
                    o.as_mut().set_total(total.min(i32::MAX as u64) as i32);
                    o.as_mut().set_results(q(&json));
                    if done {
                        o.as_mut().set_searching(false);
                    }
                });
            };
            let r = Modrinth::new().map(|m| m.blocking(&b.rules)).and_then(|m| {
                let have = have_of(&b, &m);
                let mut found = m.search(kind, &query, &b.mc_version, &b.loader, &b.rules.banned_mods, offset, &filter, &have)?;
                found.hits.iter_mut().for_each(|h| h.installed = have.contains(&h.project_id));
                // список показывается сразу, значки догружаются следом
                publish(&found.hits, found.total, false);
                m.cache_icons(&mut found.hits, &Config::dir()?.join("cache").join("icons"));
                Ok(found)
            });
            match r {
                Ok(found) => publish(&found.hits, found.total, true),
                Err(e) => {
                    let _ = qt.queue(move |mut o| {
                        if SEARCH.load(Ordering::SeqCst) == seq {
                            o.as_mut().set_searching(false);
                            o.as_mut().set_error(q(&format!("{e:#}")));
                        }
                    });
                }
            }
        });
    }

    pub fn open_project(mut self: Pin<&mut Self>, build_json: &QString, project_id: &QString) {
        let Some(b) = parse_build(build_json) else { return };
        let pid = project_id.to_string();
        let seq = PAGE.fetch_add(1, Ordering::SeqCst) + 1;
        self.as_mut().set_page(q(""));
        self.as_mut().set_error(q(""));
        self.as_mut().set_loading_page(true);
        let qt = self.qt_thread();
        std::thread::spawn(move || {
            let r = Modrinth::new().map(|m| m.blocking(&b.rules)).and_then(|m| {
                let mut page = m.page(&pid, &b.mc_version, &b.loader, &b.rules.banned_mods, &Config::dir()?.join("cache").join("pages"))?;
                describe(&mut page, &b, &m)?;
                Ok(page)
            });
            let _ = qt.queue(move |mut o| {
                if PAGE.load(Ordering::SeqCst) != seq {
                    return;
                }
                o.as_mut().set_loading_page(false);
                match r {
                    Ok(page) => o.as_mut().set_page(q(&serde_json::to_string(&page).unwrap_or_default())),
                    Err(e) => o.as_mut().set_error(q(&format!("{e:#}"))),
                }
            });
        });
    }

    pub fn close_project(mut self: Pin<&mut Self>) {
        PAGE.fetch_add(1, Ordering::SeqCst);
        self.as_mut().set_page(q(""));
        self.as_mut().set_loading_page(false);
        self.as_mut().set_error(q(""));
    }

    pub fn resolve(mut self: Pin<&mut Self>, build_json: &QString, kind: &QString, project_id: &QString, version_id: &QString) {
        let (Some(b), Some(kind)) = (parse_build(build_json), Kind::parse(&kind.to_string())) else { return };
        let pid = project_id.to_string();
        let version = version_id.to_string();
        self.as_mut().set_resolving(true);
        self.as_mut().set_error(q(""));
        self.as_mut().set_plan(q(""));
        self.as_mut().set_notice(q(""));
        let build = build_json.to_string();
        let qt = self.qt_thread();
        std::thread::spawn(move || {
            let r = Modrinth::new().map(|m| m.blocking(&b.rules)).and_then(|m| {
                let mut have = have_of(&b, &m);
                if root_of(&b).is_some_and(|r| content::locked_projects(&r, &rules_of(&b)).contains(&pid)) {
                    anyhow::bail!("этот мод закреплён сборкой");
                }
                // другую версию уже установленного поставить можно
                have.remove(&pid);
                let plan = m.resolve_version(kind, &pid, Some(version.as_str()).filter(|v| !v.is_empty()), &b.mc_version, &b.loader, &have, &b.rules.banned_mods)?;
                allowed(&b, plan)
            });
            publish_plan(&qt, build, r);
        });
    }

    pub fn resolve_many(mut self: Pin<&mut Self>, build_json: &QString, items_json: &QString) {
        let Some(b) = parse_build(build_json) else { return };
        let picks: Vec<serde_json::Value> = serde_json::from_str(&items_json.to_string()).unwrap_or_default();
        let items: Vec<(Kind, String)> = picks.iter().filter_map(|p| Some((Kind::parse(p["kind"].as_str()?)?, p["id"].as_str()?.to_string()))).collect();
        if items.is_empty() {
            return;
        }
        self.as_mut().set_resolving(true);
        self.as_mut().set_error(q(""));
        self.as_mut().set_plan(q(""));
        self.as_mut().set_notice(q(""));
        let build = build_json.to_string();
        let qt = self.qt_thread();
        std::thread::spawn(move || {
            let r = Modrinth::new().map(|m| m.blocking(&b.rules)).and_then(|m| {
                let have = have_of(&b, &m);
                let locked = root_of(&b).map(|r| content::locked_projects(&r, &rules_of(&b))).unwrap_or_default();
                if items.iter().any(|(_, id)| locked.contains(id)) {
                    anyhow::bail!("этот мод закреплён сборкой");
                }
                allowed(&b, m.resolve_many(&items, &b.mc_version, &b.loader, &have, &b.rules.banned_mods)?)
            });
            publish_plan(&qt, build, r);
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
                let _work = content::WORK.lock().unwrap_or_else(|e| e.into_inner());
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
                })?;
                identify(&root, &m);
                // выбранная версия включается, прежние остаются выключенными
                for step in plan.iter().filter(|p| !p.replace) {
                    content::set_enabled(&root, &rules_of(&b), &step.path, true)?;
                }
                Ok(())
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
        let Some(b) = parse_build(build_json) else { return };
        let qt = self.qt_thread();
        // чтение описаний из десятков jar не должно держать окно
        std::thread::spawn(move || {
            publish_installed(&qt, &b);
            // потом узнаём новые файлы на Modrinth и показываем их версии
            if let (Some(root), Ok(m)) = (root_of(&b), Modrinth::new()) {
                // в том числе положенное игроком в папку вручную
                // пока идёт запуск, игра или установка, файлы не трогаем
                if let Ok(_work) = content::WORK.try_lock() {
                    let _ = content::adopt(&root, &m, &rules_of(&b), &b.mc_version, &b.loader, &b.rules.banned_mods);
                }
                if ids::identify(&root, &m).is_ok() {
                    publish_installed(&qt, &b);
                }
            }
        });
    }

    pub fn set_file_enabled(mut self: Pin<&mut Self>, build_json: &QString, path: &QString, enabled: bool) {
        let Some(b) = parse_build(build_json) else { return };
        if let Some(root) = root_of(&b) {
            if let Err(e) = content::set_enabled(&root, &rules_of(&b), &path.to_string(), enabled) {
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
            let mut have = root_of(&b).map(|r| modrinth::list_installed(&r)).unwrap_or_default();
            have.retain(|i| b.rules.allows_own(i.kind.project_type()));
            let r = Modrinth::new().map(|m| m.blocking(&b.rules)).and_then(|m| m.updates(&have, &b.mc_version, &b.loader, &b.rules.banned_mods));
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

    pub fn remove(mut self: Pin<&mut Self>, build_json: &QString, path: &QString) {
        let Some(b) = parse_build(build_json) else { return };
        if let Some(root) = root_of(&b) {
            if let Err(e) = content::remove(&root, &path.to_string()) {
                self.as_mut().set_error(q(&format!("{e:#}")));
            }
        }
        publish_installed(&self.qt_thread(), &b);
    }
}
