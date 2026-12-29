//! Ядро лаунчера VOID VRPG. Не зависит от интерфейса: им пользуются консольный клиент и (позже) Qt.
//!
//! Поток запуска: привязка устройства (`link`) один раз, затем на каждый запуск игры:
//! сверить активный аккаунт Steam с привязанным, получить у панели свежий ключ запуска и стартовать игру
//! с переменными `VOID_LAUNCH_KEY` и `VOID_STEAM_ID` (их читает клиентский мод `vrpg_client`).

/// Имя устройства для личного кабинета: имя компьютера или «Лаунчер».
pub fn device_name() -> String {
    let host = std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).unwrap_or_default();
    if host.is_empty() { "Лаунчер".into() } else { host }
}

pub mod censor;
pub mod content;
pub mod ids;
pub mod api;
pub mod config;
pub mod discord;
pub mod extras;
pub mod files;
pub mod friendly;
pub mod minecraft;
pub mod outbox;
pub mod game;
pub mod java;
pub mod launch;
pub mod modrinth;
pub mod link;
pub mod merge;
pub mod steam;
pub mod store;
pub mod sync;
pub mod uninstall;
pub mod update;

/// Дочерний процесс без окна консоли: у лаунчера своей консоли нет, и без флага Windows открывала бы
/// новое окно для каждого `java`, `taskkill` или `cmd`.
pub fn command(program: impl AsRef<std::ffi::OsStr>) -> std::process::Command {
    #[allow(unused_mut)]
    let mut cmd = std::process::Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}
