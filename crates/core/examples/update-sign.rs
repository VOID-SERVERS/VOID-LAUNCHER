//! Ключ и описание обновления. В программу игрока не входит.
//!
//! `cargo run -p vrpg-core --example update-sign -- keygen <файл>` — новый закрытый ключ в файл, открытый на экран.
//! `… -- manifest <папка с пакетами> <версия> <адрес файлов релиза>` — `latest.json` в той же папке;
//! ключи берутся из `VOID_UPDATE_SIGNING_KEY` (закрытый) и `VOID_DEFAULT_UPDATE_KEY` (открытый, вшитый в лаунчер).

use std::io::Write;
use std::path::Path;

use anyhow::{Context, Result, bail};
use vrpg_core::update::{self, LINUX_APPIMAGE, Release, WINDOWS_SETUP};

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["keygen", file] => keygen(Path::new(file)),
        ["manifest", dir, version, base] => manifest(Path::new(dir), version, base),
        _ => bail!("использование: keygen <файл> | manifest <папка> <версия> <адрес>"),
    }
}

fn keygen(file: &Path) -> Result<()> {
    let secret = update::generate_secret();
    // готовый ключ не перезаписываем: без него установленные лаунчеры перестанут обновляться
    let mut out = std::fs::OpenOptions::new().write(true).create_new(true).open(file).with_context(|| format!("файл {} уже есть или недоступен", file.display()))?;
    out.write_all(secret.as_bytes())?;
    println!("Закрытый ключ записан в {}. Никому его не показывайте и сохраните копию.", file.display());
    println!("Открытый ключ: {}", update::public_key(&secret)?);
    Ok(())
}

fn manifest(dir: &Path, version: &str, base: &str) -> Result<()> {
    let secret = std::env::var("VOID_UPDATE_SIGNING_KEY").unwrap_or_default();
    let public = std::env::var("VOID_DEFAULT_UPDATE_KEY").unwrap_or_default();
    if secret.trim().is_empty() || public.trim().is_empty() {
        bail!("не задан VOID_UPDATE_SIGNING_KEY или VOID_DEFAULT_UPDATE_KEY");
    }
    let mut files = std::collections::BTreeMap::new();
    for (platform, name) in [(WINDOWS_SETUP, format!("VoidLauncher-{version}-setup.exe")), (LINUX_APPIMAGE, format!("VoidLauncher-{version}-x86_64.AppImage"))] {
        let data = std::fs::read(dir.join(&name)).with_context(|| format!("нет файла {name}"))?;
        let package = update::sign_package(&secret, version, platform, &format!("{}/{name}", base.trim_end_matches('/')), &data)?;
        // пара ключей должна сходиться, иначе обновления не примет ни один лаунчер
        update::verify(public.trim(), version, platform, &package).context("закрытый ключ не подходит к вшитому открытому")?;
        files.insert(platform.to_string(), package);
    }
    let release = Release { version: version.to_string(), notes: String::new(), files };
    std::fs::write(dir.join("latest.json"), serde_json::to_string_pretty(&release)?)?;
    println!("latest.json: {version}, файлов {}", release.files.len());
    Ok(())
}
