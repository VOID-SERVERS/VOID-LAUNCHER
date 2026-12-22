//! Состояние игры для QML: проверка и обновление файлов сборки, запуск, журнал, статусы сборок.
//! Вся работа идёт в фоновых потоках, результаты возвращаются в поток Qt.

use std::io::{BufRead, BufReader};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use vrpg_core::api::{Build, PanelClient, PanelError};
use vrpg_core::config::Config;
use vrpg_core::game::{self, BuildStatus, GuardOutcome};
use vrpg_core::store::{OsTokenStore, TokenStore};
use vrpg_core::sync::{HttpSource, Progress, Source};
use vrpg_core::{launch, steam};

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
        /// Этап: idle, checking, removing, downloading, java, launching, running, error.
        #[qproperty(QString, phase)]
        /// Доля выполнения этапа от 0 до 1; отрицательное значение — неопределённый прогресс.
        #[qproperty(f64, progress)]
        /// Пояснение к этапу (например, имя скачиваемого файла).
        #[qproperty(QString, detail)]
        /// Итог или ошибка простым языком.
        #[qproperty(QString, message)]
        /// Журнал игры.
        #[qproperty(QString, log)]
        /// Сборка, с которой сейчас работаем.
        #[qproperty(QString, active_slug, cxx_name = "activeSlug")]
        /// Статусы сборок: JSON-объект «имя → notinstalled | update | ready».
        #[qproperty(QString, statuses)]
        /// Каталоги игры по сборкам: JSON-объект «имя → путь».
        #[qproperty(QString, dirs)]
        type Game = super::GameRust;

        #[qinvokable]
        fn play(self: Pin<&mut Game>, build_json: &QString);

        #[qinvokable]
        fn stop(self: Pin<&mut Game>);

        #[qinvokable]
        fn check(self: Pin<&mut Game>, build_json: &QString);

        #[qinvokable]
        #[cxx_name = "clearLog"]
        fn clear_log(self: Pin<&mut Game>);

        #[qinvokable]
        #[cxx_name = "setDir"]
        fn set_dir(self: Pin<&mut Game>, slug: &QString, dir: &QString);

        #[qinvokable]
        #[cxx_name = "openDir"]
        fn open_dir(self: &Game, slug: &QString);

        /// Настройки сборки в JSON: memoryMb, jvmArgs, safeMode.
        #[qinvokable]
        #[cxx_name = "buildSettings"]
        fn build_settings(self: &Game, slug: &QString) -> QString;

        #[qinvokable]
        #[cxx_name = "saveBuildSettings"]
        fn save_build_settings(self: &Game, slug: &QString, json: &QString);
    }

    impl cxx_qt::Threading for Game {}
}

use core::pin::Pin;
use cxx_qt::Threading;
use cxx_qt_lib::QString;

type Qt = cxx_qt::CxxQtThread<qobject::Game>;

#[derive(Default)]
pub struct GameRust {
    phase: QString,
    progress: f64,
    detail: QString,
    message: QString,
    log: QString,
    active_slug: QString,
    statuses: QString,
    dirs: QString,
}

static STOP: Mutex<Option<Arc<AtomicBool>>> = Mutex::new(None);
static BUSY: AtomicBool = AtomicBool::new(false);

fn q(s: &str) -> QString {
    QString::from(s)
}

fn parse_build(json: &QString) -> Option<Build> {
    serde_json::from_str(&json.to_string()).ok()
}

fn user_message(e: &anyhow::Error) -> String {
    match e.downcast_ref::<PanelError>() {
        Some(p) => p.message.clone(),
        None => vrpg_core::friendly::message(e),
    }
}

fn set_phase(qt: &Qt, phase: &'static str, progress: f64, detail: String) {
    let _ = qt.queue(move |mut o| {
        o.as_mut().set_phase(q(phase));
        o.as_mut().set_progress(progress);
        o.as_mut().set_detail(q(&detail));
    });
}

fn on_progress(qt: &Qt, p: Progress) {
    match p {
        Progress::Verifying { done, total } => set_phase(qt, "checking", frac(done as u64, total as u64), String::new()),
        Progress::Removing { done, total } => set_phase(qt, "removing", frac(done as u64, total as u64), String::new()),
        Progress::Downloading { done_bytes, total_bytes, file } => set_phase(qt, "downloading", frac(done_bytes, total_bytes), file),
    }
}

fn frac(done: u64, total: u64) -> f64 {
    if total == 0 { 1.0 } else { (done as f64 / total as f64).clamp(0.0, 1.0) }
}

fn append_log(qt: &Qt, lines: Vec<String>) {
    if lines.is_empty() {
        return;
    }
    let _ = qt.queue(move |mut o| {
        let mut text = o.as_ref().log().to_string();
        for l in lines {
            text.push_str(&l);
            text.push('\n');
        }
        // В журнале остаются последние ~200 КБ
        if text.len() > 200_000 {
            let cut = text.len() - 150_000;
            let cut = (cut..text.len()).find(|i| text.is_char_boundary(*i)).unwrap_or(0);
            text = text[cut..].to_string();
        }
        o.as_mut().set_log(q(&text));
    });
}

/// Читает поток процесса построчно и отдаёт в журнал пачками, чтобы не заваливать очередь Qt.
fn pump(qt: Qt, stream: impl std::io::Read + Send + 'static, tag: &'static str) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        let mut last = Instant::now();
        for line in BufReader::new(stream).lines().map_while(Result::ok) {
            buf.push(if tag.is_empty() { line } else { format!("{tag}{line}") });
            if last.elapsed() > Duration::from_millis(120) || buf.len() >= 200 {
                append_log(&qt, std::mem::take(&mut buf));
                last = Instant::now();
            }
        }
        append_log(&qt, buf);
    })
}

fn status_name(s: BuildStatus) -> &'static str {
    match s {
        BuildStatus::NotInstalled => "notinstalled",
        BuildStatus::UpdateAvailable => "update",
        BuildStatus::Ready => "ready",
    }
}

fn source_for(b: &Build) -> anyhow::Result<HttpSource> {
    if b.repo_url.is_empty() {
        anyhow::bail!("у сборки не задан источник файлов");
    }
    HttpSource::new(&HttpSource::raw_base(&b.repo_url, &b.git_ref))
}

/// Полный путь запуска: проверка → удаление лишнего → докачка → запуск → наблюдение за игрой.
fn run_play(qt: &Qt, b: &Build, stop: &AtomicBool) -> anyhow::Result<()> {
    let cfg = Config::load()?;
    let token = OsTokenStore::new()?.load()?.ok_or_else(|| anyhow::anyhow!("устройство не привязано"))?;
    let client = PanelClient::new(&cfg.panel_url()?)?;
    let root = cfg.build_dir(&b.slug)?;
    let settings = cfg.builds.get(&b.slug).cloned().unwrap_or_default();
    let src = source_for(b)?;
    let rules = vrpg_core::modrinth::with_user_areas(b.rules.clone());

    set_phase(qt, "checking", -1.0, String::new());
    game::restore_user_mods(&root)?; // на случай, если прошлый запуск в безопасном режиме оборвался
    let (manifest, report) = game::update(&root, &src, &rules, &mut |p| on_progress(qt, p))?;
    if report.restored > 0 {
        let n = report.restored;
        let _ = qt.queue(move |mut o| o.as_mut().set_message(q(&format!("Восстановлено файлов: {n}"))));
    }
    if stop.load(Ordering::Relaxed) {
        return Ok(());
    }

    set_phase(qt, "launching", -1.0, String::new());
    let steam_id = steam::active_steam_id()?;
    let prepared = launch::prepare(&client, &token, steam_id)?;
    let runtimes = Config::dir()?.join("runtimes");
    let java = vrpg_core::java::ensure_java(b.java_major, &runtimes, &mut |d, t| set_phase(qt, "java", frac(d, t), String::new()))
        .map_err(|e| anyhow::anyhow!("Не удалось подготовить Java {}: {e:#}", b.java_major))?;
    set_phase(qt, "launching", -1.0, String::new());
    // живёт до конца функции: после выхода из игры моды игрока возвращаются
    let _safe = if settings.safe_mode { Some(game::SafeMode::enable(&root)?) } else { None };
    let mut child = game::start(&root, &java, &settings, &prepared)?;
    let mut pumps = Vec::new();
    if let Some(o) = child.stdout.take() {
        pumps.push(pump(qt.clone(), o, ""));
    }
    if let Some(e) = child.stderr.take() {
        pumps.push(pump(qt.clone(), e, ""));
    }
    set_phase(qt, "running", -1.0, String::new());
    let _ = client.event(&token, "launch", &b.slug);

    let outcome = game::guard(&root, &manifest, &rules, &mut child, Duration::from_secs(20), stop)?;
    for p in pumps {
        let _ = p.join();
    }
    match outcome {
        GuardOutcome::Tampered(files) => {
            append_log(qt, vec![format!("[лаунчер] изменены файлы: {}", files.join(", "))]);
            let shown: Vec<&str> = files.iter().take(5).map(String::as_str).collect();
            let _ = client.event(&token, "guard_stop", &format!("{}: {} файл(ов): {}", b.slug, files.len(), shown.join(", ")));
            anyhow::bail!("Файлы игры были изменены. Игра остановлена")
        }
        GuardOutcome::Exited(code) => {
            append_log(qt, vec![format!("[лаунчер] игра закрыта, код {}", code.map(|c| c.to_string()).unwrap_or_else(|| "?".into()))]);
            Ok(())
        }
        GuardOutcome::Stopped => Ok(()),
    }
}

impl qobject::Game {
    pub fn play(mut self: Pin<&mut Self>, build_json: &QString) {
        let Some(build) = parse_build(build_json) else { return };
        if BUSY.swap(true, Ordering::SeqCst) {
            return;
        }
        self.as_mut().set_message(q(""));
        self.as_mut().set_active_slug(q(&build.slug));
        self.as_mut().set_phase(q("checking"));
        self.as_mut().set_progress(-1.0);
        let stop = Arc::new(AtomicBool::new(false));
        *STOP.lock().unwrap() = Some(stop.clone());
        let qt = self.qt_thread();
        std::thread::spawn(move || {
            let result = run_play(&qt, &build, &stop);
            BUSY.store(false, Ordering::SeqCst);
            let _ = qt.queue(move |mut o| {
                match result {
                    Ok(()) => o.as_mut().set_phase(q("idle")),
                    Err(e) => {
                        o.as_mut().set_message(q(&user_message(&e)));
                        o.as_mut().set_phase(q("error"));
                    }
                }
                o.as_mut().set_progress(0.0);
                o.as_mut().set_detail(q(""));
            });
            // После игры или ошибки статус сборки мог измениться
            if let Ok(src) = source_for(&build) {
                publish_status(&qt, &build.slug, &src);
            }
        });
    }

    pub fn stop(self: Pin<&mut Self>) {
        if let Some(s) = STOP.lock().unwrap().as_ref() {
            s.store(true, Ordering::Relaxed);
        }
    }

    pub fn check(mut self: Pin<&mut Self>, build_json: &QString) {
        let Some(build) = parse_build(build_json) else { return };
        // Папку показываем сразу, не дожидаясь сети
        let dir = Config::load().and_then(|c| c.build_dir(&build.slug)).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        publish_dir(self.as_mut(), &build.slug, &dir);
        let qt = self.qt_thread();
        std::thread::spawn(move || {
            if let Ok(src) = source_for(&build) {
                publish_status(&qt, &build.slug, &src);
            }
        });
    }

    pub fn clear_log(mut self: Pin<&mut Self>) {
        self.as_mut().set_log(q(""));
    }

    pub fn set_dir(mut self: Pin<&mut Self>, slug: &QString, dir: &QString) {
        let (slug, dir) = (slug.to_string(), dir.to_string());
        let mut cfg = Config::load().unwrap_or_default();
        cfg.builds.entry(slug.clone()).or_default().dir = dir.trim().to_string();
        if let Ok(p) = Config::path() {
            let _ = cfg.save_to(&p);
        }
        let shown = cfg.build_dir(&slug).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        publish_dir(self.as_mut(), &slug, &shown);
    }

    pub fn build_settings(&self, slug: &QString) -> QString {
        let s = Config::load().ok().and_then(|c| c.builds.get(&slug.to_string()).cloned()).unwrap_or_default();
        q(&serde_json::json!({ "memoryMb": s.memory_mb, "jvmArgs": s.jvm_args, "safeMode": s.safe_mode }).to_string())
    }

    pub fn save_build_settings(&self, slug: &QString, json: &QString) {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&json.to_string()) else { return };
        let mut cfg = Config::load().unwrap_or_default();
        let s = cfg.builds.entry(slug.to_string()).or_default();
        s.memory_mb = v["memoryMb"].as_u64().unwrap_or(0).min(65536) as u32;
        s.jvm_args = v["jvmArgs"].as_str().unwrap_or("").chars().take(500).collect();
        s.safe_mode = v["safeMode"].as_bool().unwrap_or(false);
        if let Ok(p) = Config::path() {
            let _ = cfg.save_to(&p);
        }
    }

    pub fn open_dir(&self, slug: &QString) {
        if let Ok(p) = Config::load().and_then(|c| c.build_dir(&slug.to_string())) {
            let _ = std::fs::create_dir_all(&p);
            let _ = webbrowser::open(&p.to_string_lossy());
        }
    }
}

fn merge_json(old: &str, key: &str, value: &str) -> String {
    let mut map: serde_json::Map<String, serde_json::Value> = serde_json::from_str(old).unwrap_or_default();
    map.insert(key.to_string(), serde_json::Value::String(value.to_string()));
    serde_json::Value::Object(map).to_string()
}

fn publish_dir(mut o: Pin<&mut qobject::Game>, slug: &str, dir: &str) {
    let merged = merge_json(&o.as_ref().dirs().to_string(), slug, dir);
    o.as_mut().set_dirs(q(&merged));
}

/// Узнаёт состояние сборки по манифесту источника и публикует его. Без сети статус не меняется,
/// кроме случая «не установлена», который известен локально.
fn publish_status(qt: &Qt, slug: &str, src: &dyn Source) {
    let Ok(cfg) = Config::load() else { return };
    let Ok(root) = cfg.build_dir(slug) else { return };
    let status = match src.manifest() {
        Ok(m) => Some(game::status(&root, &m)),
        Err(_) if game::read_state(&root).is_none() => Some(BuildStatus::NotInstalled),
        Err(_) => Some(BuildStatus::Ready),
    };
    if let Some(s) = status {
        let slug = slug.to_string();
        let name = status_name(s);
        let _ = qt.queue(move |mut o| {
            let merged = merge_json(&o.as_ref().statuses().to_string(), &slug, name);
            o.as_mut().set_statuses(q(&merged));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merge_json_keeps_other_keys() {
        let a = merge_json("", "x", "1");
        let b = merge_json(&a, "y", "2");
        let v: serde_json::Value = serde_json::from_str(&b).unwrap();
        assert_eq!(v["x"], "1");
        assert_eq!(v["y"], "2");
    }

    #[test]
    fn progress_fraction_is_clamped() {
        assert_eq!(frac(0, 0), 1.0);
        assert_eq!(frac(5, 10), 0.5);
        assert_eq!(frac(20, 10), 1.0);
    }
}
