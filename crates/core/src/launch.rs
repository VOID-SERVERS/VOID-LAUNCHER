//! Подготовка и запуск игры: сверка аккаунта, свежий ключ, процесс с нужным окружением.

use crate::api::PanelClient;
use crate::config::LaunchSettings;
use anyhow::{Context, Result, bail};
use std::process::{Child, Command};

/// Имена переменных окружения, которые читает клиентский мод `vrpg_client`.
pub const ENV_KEY: &str = "VRPG_LAUNCH_KEY";
pub const ENV_STEAM_ID: &str = "VRPG_STEAM_ID";

/// Всё нужное для старта игры.
#[derive(Debug, PartialEq)]
pub struct Prepared {
    pub key: String,
    pub steam_id: u64,
}

/// Сверяет активный аккаунт Steam с аккаунтом устройства. Ошибка с понятным текстом, если они разные.
pub fn check_account(device_steam_id: u64, active_steam_id: u64) -> Result<()> {
    if device_steam_id != active_steam_id {
        bail!(
            "в Steam сейчас выполнен вход под другим аккаунтом ({active_steam_id}), а лаунчер привязан к {device_steam_id}. \
             Войдите в Steam под привязанным аккаунтом"
        );
    }
    Ok(())
}

/// Проверяет аккаунт и запрашивает у панели свежий ключ запуска.
pub fn prepare(client: &PanelClient, token: &str, active_steam_id: u64) -> Result<Prepared> {
    let me = client.me(token)?;
    let device_steam: u64 = me.steam_id.parse().context("панель вернула некорректный SteamID")?;
    check_account(device_steam, active_steam_id)?;
    let key = client.launch_key(token)?;
    Ok(Prepared { key: key.key, steam_id: device_steam })
}

/// Запускает игру. Ключ и SteamID передаются только через окружение дочернего процесса.
pub fn spawn(settings: &LaunchSettings, extra_args: &[String], prepared: &Prepared) -> Result<Child> {
    if settings.program.trim().is_empty() {
        bail!("не задана команда запуска игры (launch.program в config.json)");
    }
    Command::new(&settings.program)
        .args(&settings.args)
        .args(extra_args)
        .env(ENV_KEY, &prepared.key)
        .env(ENV_STEAM_ID, prepared.steam_id.to_string())
        .spawn()
        .with_context(|| format!("не удалось запустить {}", settings.program))
}

/// Для проверки и логов: есть ли у процесса нужные переменные (сам ключ не печатаем).
pub fn describe(prepared: &Prepared) -> String {
    format!("{ENV_STEAM_ID}={}, {ENV_KEY}=<{} символов>", prepared.steam_id, prepared.key.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn account_must_match() {
        assert!(check_account(5, 5).is_ok());
        let err = check_account(5, 6).unwrap_err().to_string();
        assert!(err.contains("другим аккаунтом") && err.contains('5') && err.contains('6'));
    }

    #[test]
    fn spawn_passes_env_to_child() {
        let out = std::path::PathBuf::from(format!("vrpg-launch-test-{}.txt", std::process::id()));
        let (program, args) = if cfg!(windows) {
            (
                "cmd".to_string(),
                vec!["/C".to_string(), format!("echo %{ENV_KEY}% %{ENV_STEAM_ID}% > {}", out.display())],
            )
        } else {
            ("sh".to_string(), vec!["-c".to_string(), format!("echo ${ENV_KEY} ${ENV_STEAM_ID} > '{}'", out.display())])
        };
        let settings = LaunchSettings { program, args };
        let prepared = Prepared { key: "secret-key".into(), steam_id: 76_561_198_855_120_185 };
        let mut child = spawn(&settings, &[], &prepared).unwrap();
        assert!(child.wait().unwrap().success());
        let text = std::fs::read_to_string(&out).unwrap();
        assert!(text.contains("secret-key") && text.contains("76561198855120185"), "{text}");
        let _ = std::fs::remove_file(out);
    }

    #[test]
    fn empty_program_is_rejected() {
        let p = Prepared { key: "k".into(), steam_id: 1 };
        assert!(spawn(&LaunchSettings::default(), &[], &p).is_err());
    }

    #[test]
    fn describe_hides_the_key() {
        let d = describe(&Prepared { key: "supersecret".into(), steam_id: 7 });
        assert!(!d.contains("supersecret") && d.contains("11 символов"));
    }
}
