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

/// Имя профиля Steam из `config/loginusers.vdf` (логин аккаунта не читается).
pub fn persona_name(steam_id: u64) -> Option<String> {
    let text = std::fs::read_to_string(steam_dir()?.join("config").join("loginusers.vdf")).ok()?;
    parse_persona_name(&text, steam_id)
}

pub fn parse_persona_name(text: &str, steam_id: u64) -> Option<String> {
    let header = format!("\"{steam_id}\"");
    let block = text.split_once(&header)?.1.split_once('{')?.1;
    for line in block.lines() {
        let line = line.trim();
        if line == "}" {
            break;
        }
        if let Some(rest) = line.strip_prefix("\"PersonaName\"") {
            let v = rest.trim().strip_prefix('"')?.strip_suffix('"')?;
            let v = v.replace("\\\"", "\"").replace("\\\\", "\\");
            return (!v.trim().is_empty()).then_some(v);
        }
    }
    None
}

/// Ник в игре из имени Steam. Minecraft принимает 1–16 латинских букв, цифр и `_`: кириллица
/// транслитерируется, пробелы и дефисы становятся `_`, остальное отбрасывается.
pub fn game_nick(persona: Option<&str>, steam_id: u64) -> String {
    let mut out = String::new();
    for c in persona.unwrap_or("").chars() {
        if c.is_ascii_alphanumeric() || c == '_' {
            out.push(c);
        } else if c == ' ' || c == '-' || c == '.' {
            out.push('_');
        } else if let Some(t) = translit(c) {
            out.push_str(&t);
        }
    }
    let mut out: String = out.trim_matches('_').chars().take(16).collect();
    if out.len() < 3 {
        out = format!("Steam{:06}", steam_id % 1_000_000);
    }
    out
}

fn translit(c: char) -> Option<String> {
    let lower = c.to_lowercase().next()?;
    let s = match lower {
        'а' => "a", 'б' => "b", 'в' => "v", 'г' => "g", 'ґ' => "g", 'д' => "d", 'е' | 'э' => "e", 'ё' => "yo",
        'є' => "ye", 'ж' => "zh", 'з' => "z", 'и' | 'і' => "i", 'ї' => "yi", 'й' => "y", 'к' => "k", 'л' => "l",
        'м' => "m", 'н' => "n", 'о' => "o", 'п' => "p", 'р' => "r", 'с' => "s", 'т' => "t", 'у' | 'ў' => "u",
        'ф' => "f", 'х' => "kh", 'ц' => "ts", 'ч' => "ch", 'ш' => "sh", 'щ' => "sch", 'ы' => "y", 'ю' => "yu",
        'я' => "ya", _ => return None,
    };
    if c == lower {
        return Some(s.into());
    }
    let mut chars = s.chars();
    Some(chars.next()?.to_uppercase().chain(chars).collect())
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
    fn reads_persona_name_of_the_right_account() {
        let vdf = "\"users\"\n{\n\t\"1\"\n\t{\n\t\t\"PersonaName\"\t\t\"Other\"\n\t}\n\t\"2\"\n\t{\n\t\t\"AccountName\"\t\t\"login\"\n\t\t\"PersonaName\"\t\t\"Hellpizza\"\n\t}\n}\n";
        assert_eq!(parse_persona_name(vdf, 2).as_deref(), Some("Hellpizza"));
        assert_eq!(parse_persona_name(vdf, 3), None);
    }

    #[test]
    fn nick_fits_minecraft_rules() {
        assert_eq!(game_nick(Some("Hellpizza"), 1), "Hellpizza");
        assert_eq!(game_nick(Some("Павло Мельник"), 1), "Pavlo_Melnik");
        assert_eq!(game_nick(Some("a very long steam nickname"), 1), "a_very_long_stea");
        assert_eq!(game_nick(Some("★★"), 76_561_198_855_120_185), "Steam120185");
        assert_eq!(game_nick(None, 7), "Steam000007");
    }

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
