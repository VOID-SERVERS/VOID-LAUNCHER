//! Консольный клиент лаунчера VOID VRPG: отладка потока привязки и запуска, основа для интерфейса на Qt.

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use std::time::Duration;
use vrpg_core::api::{PanelClient, PanelError};
use vrpg_core::config::Config;
use vrpg_core::link::CallbackServer;
use vrpg_core::store::{OsTokenStore, TokenStore};
use vrpg_core::{launch, steam};

#[derive(Parser)]
#[command(name = "vrpg", version, about = "Лаунчер VOID VRPG (консольный режим)")]
struct Cli {
    #[command(subcommand)]
    command: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Привязать это устройство к аккаунту: откроет сайт, после подтверждения сохранит токен
    Link {
        /// Имя устройства в личном кабинете
        #[arg(long)]
        name: Option<String>,
        /// Не открывать браузер, только напечатать ссылку
        #[arg(long)]
        no_browser: bool,
        /// Сколько секунд ждать подтверждения
        #[arg(long, default_value_t = 300)]
        timeout: u64,
    },
    /// Показать состояние: привязка, активный аккаунт Steam, совпадение
    Status,
    /// Проверить аккаунт, получить ключ запуска и запустить игру (аргументы после `--` добавляются к команде)
    Launch {
        #[arg(last = true)]
        extra: Vec<String>,
        /// Подготовить запуск и показать результат, но не стартовать игру
        #[arg(long)]
        dry_run: bool,
    },
    /// Создать manifest.json для каталога сборки (для мейнтейнера репозитория сборок)
    Manifest {
        /// Каталог со сборкой
        dir: std::path::PathBuf,
        /// Короткое имя сборки
        #[arg(long, default_value = "")]
        build: String,
        /// Каталоги, где лишние файлы удаляются (повторяемый параметр)
        #[arg(long)]
        managed: Vec<String>,
    },
    /// Добавить версию мода с Modrinth в сборку без самого jar (для мейнтейнера репозитория сборок)
    AddMod {
        /// Каталог со сборкой
        dir: std::path::PathBuf,
        /// Идентификаторы версий на Modrinth
        #[arg(required = true)]
        versions: Vec<String>,
    },
    /// Привести каталог к эталону из источника: проверка, удаление лишнего, докачка
    Sync {
        /// Адрес источника (каталог с manifest.json)
        source: String,
        /// Каталог игры
        dir: std::path::PathBuf,
        /// Маски файлов, которые игрок может менять (повторяемый параметр)
        #[arg(long)]
        editable: Vec<String>,
    },
    /// Установить проект с Modrinth в каталог сборки (с зависимостями и проверкой хэша)
    Content {
        /// Идентификатор или короткое имя проекта на Modrinth
        project: String,
        /// Каталог игры
        dir: std::path::PathBuf,
        #[arg(long)]
        mc: String,
        #[arg(long, default_value = "neoforge")]
        loader: String,
        /// mod, resourcepack или shader
        #[arg(long, default_value = "mod")]
        kind: String,
    },
    /// Полный путь запуска сборки: проверка, докачка, запуск Java и постпроверка (как кнопка «Играть»)
    Play {
        /// Адрес источника (каталог с manifest.json)
        source: String,
        /// Каталог игры
        dir: std::path::PathBuf,
        /// Секунды между проверками файлов во время игры
        #[arg(long, default_value_t = 20)]
        guard_interval: u64,
    },
    /// Забыть токен на этом устройстве (на сайте устройство отзывается отдельно)
    Unlink,
}

fn main() {
    if let Err(e) = run() {
        eprintln!("Ошибка: {e:#}");
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    match Cli::parse().command {
        Cmd::Link { name, no_browser, timeout } => link(name, no_browser, timeout),
        Cmd::Status => status(),
        Cmd::Launch { extra, dry_run } => launch_cmd(&extra, dry_run),
        Cmd::Manifest { dir, build, managed } => {
            let m = vrpg_core::sync::generate_manifest(&dir, &build, &managed)?;
            std::fs::write(dir.join("manifest.json"), serde_json::to_string_pretty(&m)?)?;
            println!("manifest.json: {} файлов, ревизия {}", m.files.len(), m.revision);
            Ok(())
        }
        Cmd::AddMod { dir, versions } => {
            let api = vrpg_core::modrinth::Modrinth::new()?;
            for id in versions {
                let e = api.pin_external(&dir, &id)?;
                println!("{} ({} байт)", e.path, e.size);
            }
            Ok(())
        }
        Cmd::Sync { source, dir, editable } => {
            let src = vrpg_core::sync::HttpSource::new(&source)?;
            let rules = vrpg_core::api::Rules { editable, ..Default::default() };
            let (m, rep) = vrpg_core::game::update(&dir, &src, &rules, &mut |p| {
                if let vrpg_core::sync::Progress::Downloading { done_bytes, total_bytes, file } = p {
                    if !file.is_empty() {
                        println!("скачиваю {file} ({done_bytes}/{total_bytes})");
                    }
                }
            })?;
            println!("Готово: ревизия {}, скачано {}, восстановлено {}, удалено {}", m.revision, rep.downloaded, rep.restored, rep.removed);
            Ok(())
        }
        Cmd::Play { source, dir, guard_interval } => play(&source, &dir, guard_interval),
        Cmd::Content { project, dir, mc, loader, kind } => {
            use vrpg_core::modrinth::{self, Kind, Modrinth};
            let kind = Kind::parse(&kind).context("kind: mod, resourcepack или shader")?;
            let m = Modrinth::new()?;
            let have = modrinth::list_installed(&dir).into_iter().map(|i| i.project_id).collect();
            let plan = m.resolve(kind, &project, &mc, &loader, &have, &[])?;
            for p in &plan {
                println!("{}{} {} -> {} ({} байт)", if p.dependency { "зависимость: " } else { "" }, p.title, p.version, p.path, p.size);
            }
            m.install(&dir, &plan, &mut |_, _, _| {})?;
            println!("Установлено: {}", plan.len());
            Ok(())
        }
        Cmd::Unlink => {
            OsTokenStore::new()?.clear()?;
            println!("Токен удалён из хранилища ОС. Отвяжите устройство и на сайте, в личном кабинете.");
            Ok(())
        }
    }
}

fn link(name: Option<String>, no_browser: bool, timeout: u64) -> Result<()> {
    let cfg = Config::load()?;
    let client = PanelClient::new(&cfg.panel_url()?)?;
    let server = CallbackServer::start()?;
    let url = server.link_url(client.base());
    println!("Откройте ссылку, войдите через Steam и подтвердите привязку:\n{url}");
    if !no_browser && webbrowser::open(&url).is_err() {
        println!("(браузер открыть не удалось, откройте ссылку вручную)");
    }
    let code = server.wait_for_code(Duration::from_secs(timeout))?;
    let linked = client.exchange(&code, &name.unwrap_or_else(vrpg_core::device_name))?;
    OsTokenStore::new()?.save(&linked.token)?;
    println!("Готово: устройство №{} привязано к аккаунту Steam {}.", linked.device_id, linked.steam_id);
    Ok(())
}

fn status() -> Result<()> {
    let cfg = Config::load()?;
    println!("Панель: {}", cfg.panel_url().unwrap_or_else(|e| format!("не задана ({e})")));
    let active = steam::active_steam_id();
    match &active {
        Ok(id) => println!("Активный аккаунт Steam: {id}"),
        Err(e) => println!("Активный аккаунт Steam: нет ({e})"),
    }
    let Some(token) = OsTokenStore::new()?.load()? else {
        println!("Привязка: нет. Выполните `vrpg link`.");
        return Ok(());
    };
    match PanelClient::new(&cfg.panel_url()?)?.me(&token) {
        Ok(me) => {
            println!("Привязка: устройство №{} «{}», аккаунт Steam {}", me.device_id, me.name, me.steam_id);
            match active {
                Ok(id) if id.to_string() == me.steam_id => println!("Аккаунты совпадают."),
                Ok(_) => println!("ВНИМАНИЕ: активный аккаунт Steam отличается от привязанного, запуск будет отклонён."),
                Err(_) => {}
            }
        }
        Err(e) if is_unauthorized(&e) => println!("Привязка: токен недействителен (устройство отвязано на сайте). Выполните `vrpg link`."),
        Err(e) => println!("Привязка: не удалось проверить ({e:#})"),
    }
    Ok(())
}

fn launch_cmd(extra: &[String], dry_run: bool) -> Result<()> {
    let cfg = Config::load()?;
    let token = OsTokenStore::new()?.load()?.context("устройство не привязано: выполните `vrpg link`")?;
    let client = PanelClient::new(&cfg.panel_url()?)?;
    let active = steam::active_steam_id()?;
    let prepared = match launch::prepare(&client, &token, active) {
        Ok(p) => p,
        Err(e) if is_unauthorized(&e) => {
            OsTokenStore::new()?.clear()?;
            anyhow::bail!("устройство отвязано на сайте, токен удалён. Выполните `vrpg link`");
        }
        Err(e) => return Err(e),
    };
    println!("Подготовлено: {}", launch::describe(&prepared));
    if dry_run {
        return Ok(());
    }
    let mut child = launch::spawn(&cfg.launch, extra, &prepared)?;
    println!("Игра запущена (процесс {}). Ожидаю завершения…", child.id());
    let status = child.wait()?;
    println!("Игра завершилась: {status}");
    Ok(())
}

fn play(source: &str, dir: &std::path::Path, guard_interval: u64) -> Result<()> {
    use vrpg_core::game::{self, GuardOutcome};
    use std::sync::atomic::AtomicBool;
    let cfg = Config::load()?;
    let token = OsTokenStore::new()?.load()?.context("устройство не привязано: выполните `vrpg link`")?;
    let client = PanelClient::new(&cfg.panel_url()?)?;
    let src = vrpg_core::sync::HttpSource::new(source)?;
    let rules = vrpg_core::modrinth::with_user_areas(vrpg_core::api::Rules::default());
    let (manifest, rep) = game::update(dir, &src, &rules, &mut |_| {})?;
    println!("Файлы: скачано {}, восстановлено {}, удалено {}", rep.downloaded, rep.restored, rep.removed);
    let profile = game::read_profile(dir)?;
    // Java ищем только среди уже установленных: этот путь ничего не скачивает
    let runtimes = Config::dir()?.join("runtimes");
    let java = game::find_java(profile.java, &runtimes).with_context(|| format!("Java {} не найдена", profile.java))?;
    let prepared = launch::prepare(&client, &token, steam::active_steam_id()?)?;
    let settings = cfg.builds.get("cli").cloned().unwrap_or_default();
    let mut child = game::start(dir, &java, &settings, &prepared)?;
    println!("Игра запущена (процесс {})", child.id());
    let stdout = child.stdout.take();
    let pump = stdout.map(|o| std::thread::spawn(move || {
        use std::io::BufRead;
        for l in std::io::BufReader::new(o).lines().map_while(Result::ok) {
            println!("[игра] {l}");
        }
    }));
    let stop = AtomicBool::new(false);
    let outcome = game::guard(dir, &manifest, &rules, &mut child, Duration::from_secs(guard_interval), &stop)?;
    if let Some(p) = pump {
        let _ = p.join();
    }
    match outcome {
        GuardOutcome::Exited(code) => println!("Игра закрылась, код {code:?}"),
        GuardOutcome::Tampered(files) => anyhow::bail!("Файлы игры были изменены: {}. Игра остановлена", files.join(", ")),
        GuardOutcome::Stopped => println!("Остановлено"),
    }
    Ok(())
}

fn is_unauthorized(e: &anyhow::Error) -> bool {
    e.downcast_ref::<PanelError>().is_some_and(|p| p.status == 401)
}
