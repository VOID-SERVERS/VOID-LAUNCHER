//! Активный аккаунт Steam на этом компьютере. SteamCraft берёт именно его, поэтому лаунчер обязан с ним сверяться.

use anyhow::{Context, Result, bail};

/// Смещение SteamID64 для обычных аккаунтов (индивидуальный, публичная вселенная).
const STEAM_ID64_BASE: u64 = 76_561_197_960_265_728;

/// Преобразует `accountid` (32 бита, как в реестре и vdf Steam) в SteamID64.
pub fn account_id_to_steam_id64(account_id: u32) -> u64 {
    STEAM_ID64_BASE + u64::from(account_id)
}

/// Достаёт `ActiveUser` из текста `registry.vdf` (Linux). 0 означает, что никто не вошёл.
pub fn parse_active_user_from_vdf(text: &str) -> Option<u32> {
    for line in text.lines() {
        let mut parts = line.split('"').filter(|p| !p.trim().is_empty());
        if parts.next() == Some("ActiveUser") {
            return parts.next()?.trim().parse().ok();
        }
    }
    None
}

/// SteamID64 активного пользователя; ошибка, если Steam не запущен или никто не вошёл.
pub fn active_steam_id() -> Result<u64> {
    let account = active_account_id()?;
    if account == 0 {
        bail!("Steam запущен, но вход не выполнен: войдите в Steam и повторите");
    }
    Ok(account_id_to_steam_id64(account))
}

#[cfg(windows)]
fn active_account_id() -> Result<u32> {
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;
    let key = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey("Software\\Valve\\Steam\\ActiveProcess")
        .context("Steam не запущен: не найден раздел ActiveProcess в реестре")?;
    key.get_value::<u32, _>("ActiveUser")
        .context("Steam не сообщил активного пользователя")
}

#[cfg(unix)]
fn active_account_id() -> Result<u32> {
    let home = dirs::home_dir().context("не найден домашний каталог")?;
    for rel in [".steam/registry.vdf", ".steam/steam/registry.vdf", ".local/share/Steam/registry.vdf"] {
        if let Ok(text) = std::fs::read_to_string(home.join(rel)) {
            if let Some(id) = parse_active_user_from_vdf(&text) {
                return Ok(id);
            }
        }
    }
    bail!("Steam не запущен или его registry.vdf не найден")
}

/// Картинка аккаунта из кэша клиента Steam (без обращения в сеть).
pub fn avatar_path(steam_id: u64) -> Option<std::path::PathBuf> {
    let p = steam_dir()?.join("config").join("avatarcache").join(format!("{steam_id}.png"));
    p.is_file().then_some(p)
}

#[cfg(windows)]
fn steam_dir() -> Option<std::path::PathBuf> {
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;
    let key = RegKey::predef(HKEY_CURRENT_USER).open_subkey("Software\\Valve\\Steam").ok()?;
    key.get_value::<String, _>("SteamPath").ok().map(Into::into)
}

#[cfg(unix)]
fn steam_dir() -> Option<std::path::PathBuf> {
    Some(dirs::home_dir()?.join(".steam/steam"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_account_id() {
        // значения из живой проверки: 894854457 -> 76561198855120185
        assert_eq!(account_id_to_steam_id64(894_854_457), 76_561_198_855_120_185);
        assert_eq!(account_id_to_steam_id64(1), 76_561_197_960_265_729);
    }

    #[test]
    fn parses_registry_vdf() {
        let vdf = "\"Registry\"\n{\n\t\"HKCU\"\n\t{\n\t\t\"Software\"\n\t\t{\n\t\t\t\"Valve\"\n\t\t\t{\n\t\t\t\t\"Steam\"\n\t\t\t\t{\n\t\t\t\t\t\"ActiveUser\"\t\t\"894854457\"\n\t\t\t\t}\n\t\t\t}\n\t\t}\n\t}\n}\n";
        assert_eq!(parse_active_user_from_vdf(vdf), Some(894_854_457));
        assert_eq!(parse_active_user_from_vdf("\"ActiveUser\" \"0\""), Some(0));
        assert_eq!(parse_active_user_from_vdf("ничего"), None);
        assert_eq!(parse_active_user_from_vdf("\"ActiveUser\" \"abc\""), None);
    }
}
