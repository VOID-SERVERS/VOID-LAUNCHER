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
use vrpg_core::{launch, minecraft, outbox, steam};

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
        /// Техническая причина последней ошибки («Подробности»).
        #[qproperty(QString, error_detail, cxx_name = "errorDetail")]
        /// Итог отправки отчёта.
        #[qproperty(QString, report_state, cxx_name = "reportState")]
        /// Оформление сборок: JSON-объект «имя → {cover, changes}».
        #[qproperty(QString, extras)]
        type Game = super::GameRust;

        #[qinvokable]
        fn play(self: Pin<&mut Game>, build_json: &QString);

        #[qinvokable]
        fn stop(self: Pin<&mut Game>);

        #[qinvokable]
        fn remove(self: Pin<&mut Game>, build_json: &QString, personal: bool);

        /// Размер общих данных в мегабайтах.
        #[qinvokable]
        #[cxx_name = "sharedSize"]
        fn shared_size(self: &Game) -> i32;

        #[qinvokable]
        #[cxx_name = "clearShared"]
        fn clear_shared(self: Pin<&mut Game>);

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

        /// Только установить или обновить файлы, игру не запускать.
        #[qinvokable]
        fn update(self: Pin<&mut Game>, build_json: &QString);

        /// Проверить все файлы и восстановить изменённые («Проверить целостность»).
        #[qinvokable]
        fn verify(self: Pin<&mut Game>, build_json: &QString);

        /// Файлы сборки: JSON-массив {path, category, locked, own}.
        #[qinvokable]
        fn files(self: &Game, build_json: &QString) -> QString;

        /// Вернуть файл к версии сборки.
        #[qinvokable]
        #[cxx_name = "resetFile"]
        fn reset_file(self: Pin<&mut Game>, build_json: &QString, path: &QString);

        /// Отправить отчёт: текст игрока и хвост журнала.
        #[qinvokable]
        #[cxx_name = "sendReport"]
        fn send_report(self: Pin<&mut Game>, text: &QString);

        /// Настройки сборки в JSON: memoryMb, jvmArgs, safeMode, own, width, height, fullscreen.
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
    error_detail: QString,
    report_state: QString,
    extras: QString,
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

#[derive(Clone, Copy, PartialEq)]
enum Action {
    Play,
    Update,
    Verify,
}

/// Ставит Minecraft и загрузчик, если сборка не приносит свой `launch.json`.
fn prepare_minecraft(qt: &Qt, b: &Build, java: &std::path::Path, panel: &str, stop: &AtomicBool) -> anyhow::Result<vrpg_core::game::Profile> {
    let ep = minecraft::Endpoints::official(Some(format!("{}/api/launcher/mirror", panel.trim_end_matches('/'))));
    let dir = Config::dir()?.join("minecraft");
    let req = minecraft::Request { mc_version: &b.mc_version, loader: &b.loader, loader_version: &b.loader_version, java_major: b.java_major };
    let mut last = -1.0;
    minecraft::prepare(&dir, &req, &ep, stop, &|jar, to| minecraft::run_neoforge_installer(java, jar, to, stop), &mut |done, total| {
        let f = frac(done, total);
        if f - last >= 0.005 || done == total {
            last = f;
            set_phase(qt, "minecraft", f, String::new());
        }
    })
}

/// Полный путь запуска: проверка → удаление лишнего → докачка → запуск → наблюдение за игрой.
fn run_play(qt: &Qt, b: &Build, stop: &AtomicBool, action: Action) -> anyhow::Result<()> {
    let cfg = Config::load()?;
    if action == Action::Play {
        game::player_nick(steam::active_steam_id()?)?;
    }
    let token = OsTokenStore::new()?.load()?.ok_or_else(|| anyhow::anyhow!("устройство не привязано"))?;
    let client = PanelClient::new(&cfg.panel_url()?)?;
    let root = cfg.build_dir(&b.slug)?;
    let settings = cfg.effective(&b.slug);
    let src = source_for(b)?;
    let rules = vrpg_core::modrinth::with_user_areas(b.rules.clone());

    set_phase(qt, "checking", -1.0, String::new());
    game::restore_user_mods(&root)?; // на случай, если прошлый запуск в безопасном режиме оборвался
    // до конца игры файлы сборки никто другой не меняет
    let _work = vrpg_core::content::WORK.lock().unwrap_or_else(|e| e.into_inner());
    // своё из Modrinth берётся на учёт раньше, чем очистка сочтёт его лишним
    let adopted = vrpg_core::modrinth::Modrinth::new().and_then(|m| vrpg_core::content::adopt(&root, &m.blocking(&b.rules), &rules, &b.mc_version, &b.loader, &b.rules.banned_mods));
    match adopted {
        Ok(taken) if !taken.is_empty() => append_log(qt, vec![format!("[лаунчер] ваши файлы с Modrinth взяты на учёт: {}", taken.join(", "))]),
        Ok(_) => {}
        Err(e) => {
            let parked = vrpg_core::content::park_unchecked(&root)?;
            if !parked.is_empty() {
                append_log(qt, vec![format!("[лаунчер] Modrinth не ответил ({e:#}), положенные вами моды выключены до проверки: {}", parked.join(", "))]);
            }
        }
    }
    let (manifest, report) = game::update_cancellable(&root, &src, &rules, &mut |p| on_progress(qt, p), stop)?;
    if action == Action::Verify && report.restored + report.downloaded + report.removed == 0 {
        let _ = qt.queue(|mut o| o.as_mut().set_message(q("Все файлы в порядке")));
    }
    if report.restored > 0 {
        let n = report.restored;
        let _ = qt.queue(move |mut o| o.as_mut().set_message(q(&format!("Восстановлено файлов: {n}"))));
    }
    if !report.disabled.is_empty() {
        let names = report.disabled.join(", ");
        append_log(qt, vec![format!("[лаунчер] выключены ваши файлы (дубли модов сборки или запрещённый ею свой контент): {names}")]);
        let _ = qt.queue(move |mut o| o.as_mut().set_message(q(&format!("Выключены ваши файлы, в этой сборке они не используются: {names}"))));
    }
    if !report.conflicts.is_empty() {
        append_log(qt, vec![format!("[лаунчер] эти настройки поменяли и вы, и сборка, оставлены ваши (версии сборки в .vrpg/conflicts): {}", report.conflicts.join(", "))]);
    }
    if !report.skipped.is_empty() {
        append_log(qt, vec![format!("[лаунчер] настройки оставлены как есть, изменения сборки не перенесены: {}", report.skipped.join(", "))]);
    }
    if stop.load(Ordering::Relaxed) || action == Action::Verify {
        return Ok(());
    }
    // перед игрой ключ берётся до долгих загрузок: без Steam или сайта запускать нечего
    let prepared = if action == Action::Play {
        remember_last(&b.slug);
        set_phase(qt, "launching", -1.0, String::new());
        Some(launch::prepare(&client, &token, steam::active_steam_id()?)?)
    } else {
        None
    };
    // «Установить» и «Обновить» ставят всё нужное для игры, а не только файлы сборки
    let runtimes = Config::dir()?.join("runtimes");
    let java = vrpg_core::java::ensure_java(b.java_major, &runtimes, stop, &mut |d, t| set_phase(qt, "java", frac(d, t), String::new()))
        .map_err(|e| anyhow::anyhow!("Не удалось подготовить Java {}: {e:#}", b.java_major))?;
    set_phase(qt, "launching", -1.0, String::new());
    let profile = if root.join("launch.json").is_file() || b.mc_version.is_empty() {
        game::read_profile(&root)?
    } else {
        prepare_minecraft(qt, b, &java, &cfg.panel_url()?, stop)?
    };
    let Some(prepared) = prepared else { return Ok(()) };
    if stop.load(Ordering::Relaxed) {
        return Ok(());
    }
    set_phase(qt, "launching", -1.0, String::new());
    // живёт до конца функции: после выхода из игры моды игрока возвращаются
    let _safe = if settings.safe_mode { Some(game::SafeMode::enable(&root)?) } else { None };
    let mut child = game::start_profile(&root, &profile, &java, &settings, &prepared)?;
    let mut pumps = Vec::new();
    if let Some(o) = child.stdout.take() {
        pumps.push(pump(qt.clone(), o, ""));
    }
    if let Some(e) = child.stderr.take() {
        pumps.push(pump(qt.clone(), e, ""));
    }
    set_phase(qt, "running", -1.0, String::new());
    // статус держится, пока идёт игра
    let _presence = vrpg_core::discord::playing(&b.title);
    outbox::record("launch", &b.slug);
    // панель собирает по этим событиям, какие версии сборки стоят у игроков
    let _ = client.event(&token, "launch", &format!("{} {}", b.slug, manifest.revision));

    let outcome = game::guard(&root, &manifest, &rules, &mut child, Duration::from_secs(20), stop)?;
    for p in pumps {
        let _ = p.join();
    }
    match outcome {
        GuardOutcome::Tampered(files) => {
            append_log(qt, vec![format!("[лаунчер] изменены файлы: {}", files.join(", "))]);
            let shown: Vec<&str> = files.iter().take(5).map(String::as_str).collect();
            let detail = format!("{}: {} файл(ов): {}", b.slug, files.len(), shown.join(", "));
            outbox::record("guard_stop", &detail);
            let _ = client.event(&token, "guard_stop", &detail);
            anyhow::bail!("Файлы игры были изменены. Игра остановлена")
        }
        GuardOutcome::Exited(code) => {
            append_log(qt, vec![format!("[лаунчер] игра закрыта, код {}", code.map(|c| c.to_string()).unwrap_or_else(|| "?".into()))]);
            Ok(())
        }
        GuardOutcome::Stopped => Ok(()),
    }
}

fn remember_last(slug: &str) {
    let mut cfg = Config::load().unwrap_or_default();
    cfg.ui.last_build = slug.to_string();
    if let Ok(p) = Config::path() {
        let _ = cfg.save_to(&p);
    }
}

impl qobject::Game {
    pub fn play(self: Pin<&mut Self>, build_json: &QString) {
        self.run(build_json, Action::Play);
    }

    pub fn update(self: Pin<&mut Self>, build_json: &QString) {
        self.run(build_json, Action::Update);
    }

    pub fn verify(self: Pin<&mut Self>, build_json: &QString) {
        self.run(build_json, Action::Verify);
    }

    pub fn remove(mut self: Pin<&mut Self>, build_json: &QString, personal: bool) {
        let Some(b) = parse_build(build_json) else { return };
        if BUSY.swap(true, Ordering::SeqCst) {
            return;
        }
        self.as_mut().set_active_slug(q(&b.slug));
        self.as_mut().set_message(q(""));
        self.as_mut().set_error_detail(q(""));
        self.as_mut().set_phase(q("uninstalling"));
        self.as_mut().set_progress(-1.0);
        let qt = self.qt_thread();
        std::thread::spawn(move || {
            let r = (|| -> anyhow::Result<()> { vrpg_core::uninstall::uninstall(&Config::load()?.build_dir(&b.slug)?, personal) })();
            BUSY.store(false, Ordering::SeqCst);
            let _ = qt.queue(move |mut o| {
                match r {
                    Ok(()) => {
                        o.as_mut().set_message(q("Сборка удалена"));
                        o.as_mut().set_phase(q("idle"));
                    }
                    Err(e) => {
                        o.as_mut().set_error_detail(q(&format!("{e:#}")));
                        o.as_mut().set_message(q(&user_message(&e)));
                        o.as_mut().set_phase(q("error"));
                    }
                }
                o.as_mut().set_progress(0.0);
            });
            if let Ok(src) = source_for(&b) {
                publish_status(&qt, &b.slug, &src);
            }
        });
    }

    pub fn shared_size(&self) -> i32 {
        let bytes = Config::dir().map(|d| vrpg_core::uninstall::shared_size(&d)).unwrap_or(0);
        i32::try_from(bytes / (1024 * 1024)).unwrap_or(i32::MAX)
    }

    pub fn clear_shared(mut self: Pin<&mut Self>) {
        if BUSY.swap(true, Ordering::SeqCst) {
            return;
        }
        self.as_mut().set_active_slug(q(""));
        self.as_mut().set_message(q(""));
        self.as_mut().set_error_detail(q(""));
        self.as_mut().set_phase(q("uninstalling"));
        self.as_mut().set_progress(-1.0);
        let qt = self.qt_thread();
        std::thread::spawn(move || {
            let r = (|| -> anyhow::Result<()> { vrpg_core::uninstall::clear_shared(&Config::dir()?) })();
            BUSY.store(false, Ordering::SeqCst);
            let _ = qt.queue(move |mut o| {
                match r {
                    Ok(()) => {
                        o.as_mut().set_message(q("Общие данные удалены"));
                        o.as_mut().set_phase(q("idle"));
                    }
                    Err(e) => {
                        o.as_mut().set_error_detail(q(&format!("{e:#}")));
                        o.as_mut().set_message(q(&user_message(&e)));
                        o.as_mut().set_phase(q("error"));
                    }
                }
                o.as_mut().set_progress(0.0);
            });
        });
    }

    pub fn files(&self, build_json: &QString) -> QString {
        let Some(b) = parse_build(build_json) else { return q("[]") };
        let rules = vrpg_core::modrinth::with_user_areas(b.rules.clone());
        let rows = Config::load().and_then(|c| c.build_dir(&b.slug)).map(|r| vrpg_core::files::list(&r, &rules)).unwrap_or_default();
        q(&serde_json::to_string(&rows).unwrap_or_else(|_| "[]".into()))
    }

    pub fn reset_file(mut self: Pin<&mut Self>, build_json: &QString, path: &QString) {
        let Some(b) = parse_build(build_json) else { return };
        if BUSY.swap(true, Ordering::SeqCst) {
            return;
        }
        let path = path.to_string();
        self.as_mut().set_active_slug(q(&b.slug));
        self.as_mut().set_message(q(""));
        self.as_mut().set_phase(q("downloading"));
        self.as_mut().set_progress(-1.0);
        let qt = self.qt_thread();
        std::thread::spawn(move || {
            let r = (|| -> anyhow::Result<()> {
                let root = Config::load()?.build_dir(&b.slug)?;
                vrpg_core::files::reset(&root, &source_for(&b)?, &path)
            })();
            BUSY.store(false, Ordering::SeqCst);
            let _ = qt.queue(move |mut o| {
                match r {
                    Ok(()) => {
                        o.as_mut().set_message(q("Файл возвращён к версии сборки"));
                        o.as_mut().set_phase(q("idle"));
                    }
                    Err(e) => {
                        o.as_mut().set_error_detail(q(&format!("{e:#}")));
                        o.as_mut().set_message(q(&user_message(&e)));
                        o.as_mut().set_phase(q("error"));
                    }
                }
                o.as_mut().set_progress(0.0);
            });
        });
    }

    pub fn send_report(mut self: Pin<&mut Self>, text: &QString) {
        let text: String = text.to_string().chars().take(2000).collect();
        let log = self.log().to_string();
        let mut cut = log.len().saturating_sub(20_000);
        while !log.is_char_boundary(cut) {
            cut += 1;
        }
        let log = format!("{}\n{}", self.error_detail(), &log[cut..]);
        self.as_mut().set_report_state(q("Отправляем…"));
        let qt = self.qt_thread();
        std::thread::spawn(move || {
            let r = (|| -> anyhow::Result<()> {
                let token = OsTokenStore::new()?.load()?.ok_or_else(|| anyhow::anyhow!("устройство не привязано"))?;
                PanelClient::new(&Config::load()?.panel_url()?)?.report(&token, &text, &log)?;
                outbox::record("report", &text);
                Ok(())
            })();
            let _ = qt.queue(move |mut o| {
                let s = match r {
                    Ok(()) => "Отчёт отправлен".to_string(),
                    Err(e) => user_message(&e),
                };
                o.as_mut().set_report_state(q(&s));
            });
        });
    }

    fn run(mut self: Pin<&mut Self>, build_json: &QString, action: Action) {
        let Some(build) = parse_build(build_json) else { return };
        if BUSY.swap(true, Ordering::SeqCst) {
            return;
        }
        self.as_mut().set_message(q(""));
        self.as_mut().set_error_detail(q(""));
        self.as_mut().set_active_slug(q(&build.slug));
        self.as_mut().set_phase(q("checking"));
        self.as_mut().set_progress(-1.0);
        let stop = Arc::new(AtomicBool::new(false));
        *STOP.lock().unwrap() = Some(stop.clone());
        let qt = self.qt_thread();
        std::thread::spawn(move || {
            let result = run_play(&qt, &build, &stop, action);
            let cancelled = stop.load(Ordering::Relaxed);
            BUSY.store(false, Ordering::SeqCst);
            let _ = qt.queue(move |mut o| {
                match result {
                    Ok(()) => o.as_mut().set_phase(q("idle")),
                    Err(_) if cancelled => {
                        o.as_mut().set_message(q("Загрузка отменена"));
                        o.as_mut().set_phase(q("idle"));
                    }
                    Err(e) => {
                        o.as_mut().set_error_detail(q(&format!("{e:#}")));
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
                publish_extras(&qt, &build, &src);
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
                publish_extras(&qt, &build, &src);
            }
        });
    }

    pub fn clear_log(mut self: Pin<&mut Self>) {
        self.as_mut().set_log(q(""));
    }

    pub fn set_dir(mut self: Pin<&mut Self>, slug: &QString, dir: &QString) {
        let (slug, dir) = (slug.to_string(), dir.to_string());
        let mut cfg = Config::load().unwrap_or_default();
        cfg.builds.entry(slug.clone()).or_default().dir = vrpg_core::config::dir_from_input(&dir);
        if let Ok(p) = Config::path() {
            let _ = cfg.save_to(&p);
        }
        let shown = cfg.build_dir(&slug).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        publish_dir(self.as_mut(), &slug, &shown);
    }

    pub fn build_settings(&self, slug: &QString) -> QString {
        let s = Config::load().ok().and_then(|c| c.builds.get(&slug.to_string()).cloned()).unwrap_or_default();
        q(&serde_json::json!({ "memoryMb": s.memory_mb, "jvmArgs": s.jvm_args, "safeMode": s.safe_mode, "own": s.is_own(), "width": s.width, "height": s.height, "fullscreen": s.fullscreen }).to_string())
    }

    pub fn save_build_settings(&self, slug: &QString, json: &QString) {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&json.to_string()) else { return };
        let mut cfg = Config::load().unwrap_or_default();
        let s = cfg.builds.entry(slug.to_string()).or_default();
        s.memory_mb = v["memoryMb"].as_u64().unwrap_or(0).min(65536) as u32;
        s.jvm_args = v["jvmArgs"].as_str().unwrap_or("").chars().take(500).collect();
        s.safe_mode = v["safeMode"].as_bool().unwrap_or(false);
        s.own = v["own"].as_bool();
        s.width = v["width"].as_u64().unwrap_or(0).min(16384) as u32;
        s.height = v["height"].as_u64().unwrap_or(0).min(16384) as u32;
        s.fullscreen = v["fullscreen"].as_bool().unwrap_or(false);
        if let Ok(p) = Config::path() {
            let _ = cfg.save_to(&p);
        }
    }

    pub fn open_dir(&self, slug: &QString) {
        if let Ok(p) = Config::load().and_then(|c| c.build_dir(&slug.to_string())) {
            let _ = std::fs::create_dir_all(&p);
            let _ = open_in_file_manager(&p);
        }
    }
}

/// Открыть каталог в файловом менеджере. `webbrowser` здесь не годится: каталог он тоже отдаёт браузеру.
fn open_in_file_manager(dir: &std::path::Path) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // проводник понимает только обратные косые, а путь с запятой — только в кавычках
        let path = dir.to_string_lossy().replace('/', "\\");
        std::process::Command::new("explorer.exe").raw_arg(format!("\"{path}\"")).spawn()?;
    }
    #[cfg(not(windows))]
    {
        let program = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
        std::process::Command::new(program).arg(dir).spawn()?;
    }
    Ok(())
}

fn merge_json(old: &str, key: &str, value: &str) -> String {
    let mut map: serde_json::Map<String, serde_json::Value> = serde_json::from_str(old).unwrap_or_default();
    map.insert(key.to_string(), serde_json::Value::String(value.to_string()));
    serde_json::Value::Object(map).to_string()
}

fn publish_extras(qt: &Qt, build: &Build, src: &dyn Source) {
    // проверки идут параллельно (список сборок и открытая страница), а кэш картинок на диске один
    static CACHE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let Ok(dir) = Config::dir() else { return };
    let extras = vrpg_core::extras::load(src, &vrpg_core::extras::download, &dir.join("covers"), build);
    let Ok(value) = serde_json::to_value(&extras) else { return };
    let slug = build.slug.clone();
    let _ = qt.queue(move |mut o| {
        let mut map: serde_json::Map<String, serde_json::Value> = serde_json::from_str(&o.as_ref().extras().to_string()).unwrap_or_default();
        map.insert(slug, value);
        o.as_mut().set_extras(q(&serde_json::Value::Object(map).to_string()));
    });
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
