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
        Cmd::Unlink => {
            OsTokenStore::new()?.clear()?;
            println!("Токен удалён из хранилища ОС. Отвяжите устройство и на сайте, в личном кабинете.");
            Ok(())
        }
    }
}

fn device_name() -> String {
    let host = std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).unwrap_or_default();
    if host.is_empty() { "Лаунчер".into() } else { host }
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
    let linked = client.exchange(&code, &name.unwrap_or_else(device_name))?;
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

fn is_unauthorized(e: &anyhow::Error) -> bool {
    e.downcast_ref::<PanelError>().is_some_and(|p| p.status == 401)
}
