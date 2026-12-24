//! Активный аккаунт Steam на этом компьютере. SteamCraft берёт именно его, поэтому лаунчер обязан с ним сверяться.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

/// Смещение SteamID64 для обычных аккаунтов (индивидуальный, публичная вселенная).
const STEAM_ID64_BASE: u64 = 76_561_197_960_265_728;

/// Преобразует `accountid` (32 бита, как в реестре и vdf Steam) в SteamID64.
pub fn account_id_to_steam_id64(account_id: u32) -> u64 {
    STEAM_ID64_BASE + u64::from(account_id)
}

/// SteamID64 активного пользователя; ошибка, если Steam не запущен или никто не вошёл.
#[cfg(windows)]
pub fn active_steam_id() -> Result<u64> {
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;
    let key = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey("Software\\Valve\\Steam\\ActiveProcess")
        .context("Steam не запущен: не найден раздел ActiveProcess в реестре")?;
    let account = key.get_value::<u32, _>("ActiveUser").context("Steam не сообщил активного пользователя")?;
    if account == 0 {
        bail!("Steam запущен, но вход не выполнен: войдите в Steam и повторите");
    }
    Ok(account_id_to_steam_id64(account))
}

/// SteamID64 активного пользователя; ошибка, если Steam не найден, не запущен или аккаунт не определён.
#[cfg(unix)]
pub fn active_steam_id() -> Result<u64> {
    let home = dirs::home_dir().context("не найден домашний каталог")?;
    let id = account_from_files(&home)?;
    if !steam_is_running(Path::new("/proc")) {
        bail!("Steam не запущен: запустите Steam, войдите в аккаунт и повторите");
    }
    Ok(id)
}

/// Ищет процесс клиента. Видны и Flatpak с Snap, а их PID из `steam.pid` снаружи не совпадает.
/// Без `/proc` (не Linux) проверить нечем, и клиент считается запущенным.
#[cfg_attr(windows, allow(dead_code))]
fn steam_is_running(proc: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(proc) else { return true };
    entries.flatten().any(|e| {
        std::fs::read_to_string(e.path().join("comm")).is_ok_and(|name| matches!(name.trim(), "steam" | "steamwebhelper"))
    })
}

/// Где бывает Steam на Linux: каталог установки и `registry.vdf`, который к нему относится.
#[cfg_attr(windows, allow(dead_code))]
const LINUX_INSTALLS: [(&str, &str); 7] = [
    (".steam/steam", ".steam/registry.vdf"),
    (".local/share/Steam", ".steam/registry.vdf"),
    (".steam/debian-installation", ".steam/registry.vdf"),
    (".var/app/com.valvesoftware.Steam/.steam/steam", ".var/app/com.valvesoftware.Steam/.steam/registry.vdf"),
    (".var/app/com.valvesoftware.Steam/.local/share/Steam", ".var/app/com.valvesoftware.Steam/.steam/registry.vdf"),
    ("snap/steam/common/.local/share/Steam", "snap/steam/common/.steam/registry.vdf"),
    ("snap/steam/common/.steam/steam", "snap/steam/common/.steam/registry.vdf"),
];

/// Установки, где кто-то входил в аккаунт, начиная с использованной последней.
#[cfg_attr(windows, allow(dead_code))]
fn linux_installs(home: &Path) -> Vec<(PathBuf, PathBuf)> {
    let mut found: Vec<_> = LINUX_INSTALLS
        .iter()
        .filter_map(|(root, registry)| {
            let root = home.join(root);
            let used = std::fs::metadata(root.join("config").join("loginusers.vdf")).and_then(|m| m.modified()).ok()?;
            Some((used, root, home.join(registry)))
        })
        .collect();
    found.sort_by(|a, b| b.0.cmp(&a.0));
    found.into_iter().map(|(_, root, registry)| (root, registry)).collect()
}

/// Аккаунт по файлам клиента. Ключ `ActiveUser` есть не во всех сборках Steam для Linux, поэтому дальше
/// берётся аккаунт автовхода, затем помеченный последним. Из нескольких наугад не выбирается.
#[cfg_attr(windows, allow(dead_code))]
fn account_from_files(home: &Path) -> Result<u64> {
    let installs = linux_installs(home);
    if installs.is_empty() {
        bail!("Steam не найден. Проверены обычная установка, Flatpak и Snap: установите Steam и войдите в аккаунт");
    }
    for (root, registry) in &installs {
        let registry = std::fs::read_to_string(registry).unwrap_or_default();
        if let Some(id) = vdf_value(&registry, "ActiveUser").and_then(|v| v.parse::<u32>().ok()).filter(|id| *id != 0) {
            return Ok(account_id_to_steam_id64(id));
        }
        let users = std::fs::read_to_string(root.join("config").join("loginusers.vdf")).unwrap_or_default();
        if let Some(id) = pick_account(&parse_accounts(&users), vdf_value(&registry, "AutoLoginUser")) {
            return Ok(id);
        }
    }
    let checked: Vec<String> = installs.iter().map(|(root, _)| root.display().to_string()).collect();
    bail!("Не удалось определить аккаунт Steam: войдите в Steam и повторите. Проверено: {}", checked.join(", "))
}

/// Пара `"ключ" "значение"` из строки vdf.
#[cfg_attr(windows, allow(dead_code))]
fn vdf_pair(line: &str) -> Option<(&str, &str)> {
    let mut parts = line.split('"').filter(|p| !p.trim().is_empty());
    Some((parts.next()?, parts.next()?))
}

/// Значение ключа из текста vdf. Регистр ключей у Steam от версии к версии разный.
#[cfg_attr(windows, allow(dead_code))]
fn vdf_value<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines().filter_map(vdf_pair).find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v)
}

/// Запись из `loginusers.vdf`. Логин нужен только для сверки с автовходом и никуда не выводится.
#[cfg_attr(windows, allow(dead_code))]
struct Account<'a> {
    id: u64,
    login: &'a str,
    most_recent: bool,
}

#[cfg_attr(windows, allow(dead_code))]
fn parse_accounts(text: &str) -> Vec<Account<'_>> {
    let mut accounts: Vec<Account> = Vec::new();
    for line in text.lines() {
        if let Some((key, value)) = vdf_pair(line) {
            let Some(last) = accounts.last_mut() else { continue };
            if key.eq_ignore_ascii_case("AccountName") {
                last.login = value;
            } else if key.eq_ignore_ascii_case("MostRecent") {
                last.most_recent = value == "1";
            }
        } else if let Ok(id) = line.trim().trim_matches('"').parse::<u64>() {
            if id > STEAM_ID64_BASE {
                accounts.push(Account { id, login: "", most_recent: false });
            }
        }
    }
    accounts
}

#[cfg_attr(windows, allow(dead_code))]
fn pick_account(accounts: &[Account], auto_login: Option<&str>) -> Option<u64> {
    let by_login = auto_login.filter(|v| !v.is_empty()).and_then(|login| accounts.iter().find(|a| a.login.eq_ignore_ascii_case(login)));
    let only = (accounts.len() == 1).then(|| &accounts[0]);
    by_login.or_else(|| accounts.iter().find(|a| a.most_recent)).or(only).map(|a| a.id)
}

/// Картинка аккаунта из кэша клиента Steam (без обращения в сеть).
pub fn avatar_path(steam_id: u64) -> Option<PathBuf> {
    steam_dirs().into_iter().map(|d| d.join("config").join("avatarcache").join(format!("{steam_id}.png"))).find(|p| p.is_file())
}

/// Имя профиля Steam из `config/loginusers.vdf`.
pub fn persona_name(steam_id: u64) -> Option<String> {
    steam_dirs().into_iter().find_map(|d| {
        let text = std::fs::read_to_string(d.join("config").join("loginusers.vdf")).ok()?;
        parse_persona_name(&text, steam_id)
    })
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
fn steam_dirs() -> Vec<PathBuf> {
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;
    let key = RegKey::predef(HKEY_CURRENT_USER).open_subkey("Software\\Valve\\Steam").ok();
    key.and_then(|k| k.get_value::<String, _>("SteamPath").ok()).map(PathBuf::from).into_iter().collect()
}

#[cfg(unix)]
fn steam_dirs() -> Vec<PathBuf> {
    dirs::home_dir().map(|home| linux_installs(&home).into_iter().map(|(root, _)| root).collect()).unwrap_or_default()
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

    const FIRST: u64 = STEAM_ID64_BASE + 1;
    const SECOND: u64 = STEAM_ID64_BASE + 2;

    fn login_users(second_is_recent: u8) -> String {
        format!(
            "\"users\"\n{{\n\t\"{FIRST}\"\n\t{{\n\t\t\"AccountName\"\t\t\"alpha\"\n\t\t\"MostRecent\"\t\t\"0\"\n\t}}\n\t\"{SECOND}\"\n\t{{\n\t\t\"AccountName\"\t\t\"beta\"\n\t\t\"mostrecent\"\t\t\"{second_is_recent}\"\n\t}}\n}}\n"
        )
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("void-steam-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(home: &Path, rel: &str, text: &str) {
        let path = home.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn active_user_from_registry_wins() {
        let home = temp("registry");
        write(&home, ".local/share/Steam/config/loginusers.vdf", &login_users(1));
        write(&home, ".steam/registry.vdf", "\t\"ActiveUser\"\t\t\"1\"\n");
        assert_eq!(account_from_files(&home).unwrap(), FIRST);
    }

    #[test]
    fn without_active_user_takes_auto_login_then_most_recent() {
        let home = temp("fallback");
        write(&home, ".local/share/Steam/config/loginusers.vdf", &login_users(1));
        assert_eq!(account_from_files(&home).unwrap(), SECOND);
        write(&home, ".steam/registry.vdf", "\"ActiveUser\" \"0\"\n\"AutoLoginUser\" \"Alpha\"\n");
        assert_eq!(account_from_files(&home).unwrap(), FIRST);
    }

    #[test]
    fn finds_flatpak_and_snap() {
        for (name, root) in [("flatpak", ".var/app/com.valvesoftware.Steam/.local/share/Steam"), ("snap", "snap/steam/common/.local/share/Steam")] {
            let home = temp(name);
            write(&home, &format!("{root}/config/loginusers.vdf"), &login_users(1));
            assert_eq!(account_from_files(&home).unwrap(), SECOND);
        }
    }

    #[test]
    fn does_not_guess_between_accounts() {
        let home = temp("guess");
        let error = account_from_files(&home).unwrap_err().to_string();
        assert!(error.starts_with("Steam не найден"), "{error}");
        write(&home, ".local/share/Steam/config/loginusers.vdf", &login_users(0));
        let error = account_from_files(&home).unwrap_err().to_string();
        assert!(error.starts_with("Не удалось определить аккаунт"), "{error}");
        assert!(!error.contains("alpha"), "{error}");
    }

    #[test]
    fn detects_the_client_process() {
        let proc = temp("proc");
        write(&proc, "10/comm", "steam.sh\n");
        assert!(!steam_is_running(&proc));
        write(&proc, "11/comm", "steam\n");
        assert!(steam_is_running(&proc));
    }
}
