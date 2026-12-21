//! РџРѕРґРіРѕС‚РѕРІРєР° Рё Р·Р°РїСѓСЃРє РёРіСЂС‹: СЃРІРµСЂРєР° Р°РєРєР°СѓРЅС‚Р°, СЃРІРµР¶РёР№ РєР»СЋС‡, РїСЂРѕС†РµСЃСЃ СЃ РЅСѓР¶РЅС‹Рј РѕРєСЂСѓР¶РµРЅРёРµРј.

use crate::api::PanelClient;
use crate::config::LaunchSettings;
use anyhow::{Context, Result, bail};
use std::process::{Child, Command};

/// РРјРµРЅР° РїРµСЂРµРјРµРЅРЅС‹С… РѕРєСЂСѓР¶РµРЅРёСЏ, РєРѕС‚РѕСЂС‹Рµ С‡РёС‚Р°РµС‚ РєР»РёРµРЅС‚СЃРєРёР№ РјРѕРґ `vrpg_client`.
pub const ENV_KEY: &str = "VRPG_LAUNCH_KEY";
pub const ENV_STEAM_ID: &str = "VRPG_STEAM_ID";

/// Р’СЃС‘ РЅСѓР¶РЅРѕРµ РґР»СЏ СЃС‚Р°СЂС‚Р° РёРіСЂС‹.
#[derive(Debug, PartialEq)]
pub struct Prepared {
    pub key: String,
    pub steam_id: u64,
}

/// РЎРІРµСЂСЏРµС‚ Р°РєС‚РёРІРЅС‹Р№ Р°РєРєР°СѓРЅС‚ Steam СЃ Р°РєРєР°СѓРЅС‚РѕРј СѓСЃС‚СЂРѕР№СЃС‚РІР°. РћС€РёР±РєР° СЃ РїРѕРЅСЏС‚РЅС‹Рј С‚РµРєСЃС‚РѕРј, РµСЃР»Рё РѕРЅРё СЂР°Р·РЅС‹Рµ.
pub fn check_account(device_steam_id: u64, active_steam_id: u64) -> Result<()> {
    if device_steam_id != active_steam_id {
        bail!(
            "РІ Steam СЃРµР№С‡Р°СЃ РІС‹РїРѕР»РЅРµРЅ РІС…РѕРґ РїРѕРґ РґСЂСѓРіРёРј Р°РєРєР°СѓРЅС‚РѕРј ({active_steam_id}), Р° Р»Р°СѓРЅС‡РµСЂ РїСЂРёРІСЏР·Р°РЅ Рє {device_steam_id}. \
             Р’РѕР№РґРёС‚Рµ РІ Steam РїРѕРґ РїСЂРёРІСЏР·Р°РЅРЅС‹Рј Р°РєРєР°СѓРЅС‚РѕРј"
        );
    }
    Ok(())
}

/// РџСЂРѕРІРµСЂСЏРµС‚ Р°РєРєР°СѓРЅС‚ Рё Р·Р°РїСЂР°С€РёРІР°РµС‚ Сѓ РїР°РЅРµР»Рё СЃРІРµР¶РёР№ РєР»СЋС‡ Р·Р°РїСѓСЃРєР°.
pub fn prepare(client: &PanelClient, token: &str, active_steam_id: u64) -> Result<Prepared> {
    let me = client.me(token)?;
    let device_steam: u64 = me.steam_id.parse().context("РїР°РЅРµР»СЊ РІРµСЂРЅСѓР»Р° РЅРµРєРѕСЂСЂРµРєС‚РЅС‹Р№ SteamID")?;
    check_account(device_steam, active_steam_id)?;
    let key = client.launch_key(token)?;
    Ok(Prepared { key: key.key, steam_id: device_steam })
}

/// Р—Р°РїСѓСЃРєР°РµС‚ РёРіСЂСѓ. РљР»СЋС‡ Рё SteamID РїРµСЂРµРґР°СЋС‚СЃСЏ С‚РѕР»СЊРєРѕ С‡РµСЂРµР· РѕРєСЂСѓР¶РµРЅРёРµ РґРѕС‡РµСЂРЅРµРіРѕ РїСЂРѕС†РµСЃСЃР°.
pub fn spawn(settings: &LaunchSettings, extra_args: &[String], prepared: &Prepared) -> Result<Child> {
    if settings.program.trim().is_empty() {
        bail!("РЅРµ Р·Р°РґР°РЅР° РєРѕРјР°РЅРґР° Р·Р°РїСѓСЃРєР° РёРіСЂС‹ (launch.program РІ config.json)");
    }
    Command::new(&settings.program)
        .args(&settings.args)
        .args(extra_args)
        .env(ENV_KEY, &prepared.key)
        .env(ENV_STEAM_ID, prepared.steam_id.to_string())
        .spawn()
        .with_context(|| format!("РЅРµ СѓРґР°Р»РѕСЃСЊ Р·Р°РїСѓСЃС‚РёС‚СЊ {}", settings.program))
}

/// Р”Р»СЏ РїСЂРѕРІРµСЂРєРё Рё Р»РѕРіРѕРІ: РµСЃС‚СЊ Р»Рё Сѓ РїСЂРѕС†РµСЃСЃР° РЅСѓР¶РЅС‹Рµ РїРµСЂРµРјРµРЅРЅС‹Рµ (СЃР°Рј РєР»СЋС‡ РЅРµ РїРµС‡Р°С‚Р°РµРј).
pub fn describe(prepared: &Prepared) -> String {
    format!("{ENV_STEAM_ID}={}, {ENV_KEY}=<{} СЃРёРјРІРѕР»РѕРІ>", prepared.steam_id, prepared.key.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn account_must_match() {
        assert!(check_account(5, 5).is_ok());
        let err = check_account(5, 6).unwrap_err().to_string();
        assert!(err.contains("РґСЂСѓРіРёРј Р°РєРєР°СѓРЅС‚РѕРј") && err.contains('5') && err.contains('6'));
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
        assert!(!d.contains("supersecret") && d.contains("11 СЃРёРјРІРѕР»РѕРІ"));
    }
}
