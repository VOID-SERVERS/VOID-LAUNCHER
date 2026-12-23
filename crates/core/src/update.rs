//! Автообновление лаунчера: описание релиза в JSON, проверка SHA-256 файла и подписи ed25519.
//!
//! Описание релиза `latest.json` создаётся сборкой на GitHub:
//! `{"version":"0.2.0","notes":"…","files":{"windows-setup":{"url":"https://…","sha256":"hex","signature":"hex"}}}`
//! Подписывается строка из версии, платформы и SHA-256 файла, поэтому старый файл или файл другой
//! системы нельзя выдать за новое обновление. Открытый ключ вшит в лаунчер.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Установщик Windows.
pub const WINDOWS_SETUP: &str = "windows-setup";
/// Linux AppImage: заменяет сам себя.
pub const LINUX_APPIMAGE: &str = "linux-appimage";

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct Release {
    pub version: String,
    #[serde(default)]
    pub notes: String,
    pub files: BTreeMap<String, Package>,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct Package {
    pub url: String,
    pub sha256: String,
    pub signature: String,
}

/// Как можно обновить эту копию лаунчера.
#[derive(Debug, Clone, PartialEq)]
pub enum Install {
    /// Поставлен установщиком Windows: запускается новый установщик.
    WindowsSetup,
    /// Запущен из AppImage: файл заменяется новым.
    AppImage(PathBuf),
    /// Переносимая версия, .deb, .pkg.tar.zst: обновляет сам игрок со страницы «Скачать».
    Manual,
}

/// Установщик кладёт рядом `uninstall.exe`, переносимая версия — нет.
pub fn install_kind() -> Install {
    if cfg!(windows) {
        let installed = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join("uninstall.exe").is_file()));
        if installed == Some(true) { Install::WindowsSetup } else { Install::Manual }
    } else {
        match std::env::var_os("APPIMAGE").map(PathBuf::from) {
            Some(p) if p.is_file() => Install::AppImage(p),
            _ => Install::Manual,
        }
    }
}

/// Разбирает `1.2.3` (необязательный префикс `v`, хвост после `-` отбрасывается) в тройку чисел.
pub fn parse_version(v: &str) -> Option<(u64, u64, u64)> {
    let v = v.trim().trim_start_matches('v');
    let core = v.split(['-', '+']).next()?;
    let mut it = core.split('.');
    let a = it.next()?.parse().ok()?;
    let b = it.next().unwrap_or("0").parse().ok()?;
    let c = it.next().unwrap_or("0").parse().ok()?;
    Some((a, b, c))
}

/// Новее ли `candidate`, чем `current`.
pub fn is_newer(candidate: &str, current: &str) -> bool {
    match (parse_version(candidate), parse_version(current)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}

/// Что именно подписывается.
fn signed_message(version: &str, platform: &str, sha256_hex: &str) -> Vec<u8> {
    format!("void-launcher\n{version}\n{platform}\n{}", sha256_hex.to_ascii_lowercase()).into_bytes()
}

fn bytes32(hex_text: &str) -> Result<[u8; 32]> {
    hex::decode(hex_text.trim())?.try_into().map_err(|_| anyhow::anyhow!("ключ должен быть 32 байта"))
}

/// Открытый ключ (hex) для закрытого.
pub fn public_key(secret_hex: &str) -> Result<String> {
    Ok(hex::encode(SigningKey::from_bytes(&bytes32(secret_hex)?).verifying_key().to_bytes()))
}

/// Новый закрытый ключ (hex).
pub fn generate_secret() -> String {
    hex::encode(rand::random::<[u8; 32]>())
}

/// Описание файла обновления с подписью.
pub fn sign_package(secret_hex: &str, version: &str, platform: &str, url: &str, data: &[u8]) -> Result<Package> {
    let sha256 = hex::encode(Sha256::digest(data));
    let signature = SigningKey::from_bytes(&bytes32(secret_hex)?).sign(&signed_message(version, platform, &sha256));
    Ok(Package { url: url.to_string(), sha256, signature: hex::encode(signature.to_bytes()) })
}

/// Проверяет подпись файла для этой версии и платформы.
pub fn verify(pubkey_hex: &str, version: &str, platform: &str, package: &Package) -> Result<()> {
    let sig: [u8; 64] = hex::decode(&package.signature)?.try_into().map_err(|_| anyhow::anyhow!("подпись должна быть 64 байта"))?;
    VerifyingKey::from_bytes(&bytes32(pubkey_hex)?)?
        .verify(&signed_message(version, platform, &package.sha256), &Signature::from_bytes(&sig))
        .context("подпись обновления неверна")
}

/// Куда смотреть за обновлениями: адрес `latest.json` и открытый ключ издателя.
/// Задаются переменными `VOID_UPDATE_URL` / `VOID_UPDATE_KEY` или вшиваются при сборке релиза.
/// Без обоих значений обновления отключены. Отдельного канала бета-версий пока нет.
pub fn endpoint() -> Option<(String, String)> {
    let pick = |env: &str, built: Option<&str>| {
        std::env::var(env).ok().or(built.map(str::to_string)).map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
    };
    let url = pick("VOID_UPDATE_URL", option_env!("VOID_DEFAULT_UPDATE_URL"))?;
    let key = pick("VOID_UPDATE_KEY", option_env!("VOID_DEFAULT_UPDATE_KEY"))?;
    Some((url, key))
}

/// Запрашивает описание релиза. `None` — новой версии нет.
pub fn check(manifest_url: &str, current: &str) -> Result<Option<Release>> {
    let http = reqwest::blocking::Client::builder().timeout(std::time::Duration::from_secs(15)).build()?;
    let rel: Release = http.get(manifest_url).send()?.error_for_status()?.json()?;
    Ok(is_newer(&rel.version, current).then_some(rel))
}

/// Скачивает файл обновления для `platform` в `dest`, сверяет подпись и SHA-256.
pub fn download(rel: &Release, platform: &str, pubkey_hex: &str, dest: &Path) -> Result<()> {
    let package = rel.files.get(platform).context("в этом обновлении нет файла для вашей системы")?;
    verify(pubkey_hex, &rel.version, platform, package)?;
    let http = reqwest::blocking::Client::builder().timeout(std::time::Duration::from_secs(600)).build()?;
    let bytes = http.get(&package.url).send()?.error_for_status()?.bytes()?;
    if !hex::encode(Sha256::digest(&bytes)).eq_ignore_ascii_case(&package.sha256) {
        bail!("контрольная сумма обновления не совпала");
    }
    std::fs::write(dest, &bytes)?;
    Ok(())
}

/// Скачивает обновление и готовит его к запуску. Возвращает файл, который надо запустить перед выходом.
pub fn prepare(rel: &Release, install: &Install, pubkey_hex: &str) -> Result<PathBuf> {
    match install {
        Install::WindowsSetup => {
            // имя задаём сами: адрес из описания не подписан
            let (a, b, c) = parse_version(&rel.version).context("непонятная версия обновления")?;
            let dest = std::env::temp_dir().join(format!("VoidLauncher-{a}.{b}.{c}-setup.exe"));
            download(rel, WINDOWS_SETUP, pubkey_hex, &dest)?;
            Ok(dest)
        }
        Install::AppImage(current) => {
            let mut next = current.clone().into_os_string();
            next.push(".new");
            let next = PathBuf::from(next);
            download(rel, LINUX_APPIMAGE, pubkey_hex, &next)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&next, std::fs::Permissions::from_mode(0o755))?;
            }
            std::fs::rename(&next, current)?;
            Ok(current.clone())
        }
        Install::Manual => bail!("эта версия лаунчера обновляется вручную"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare() {
        assert!(is_newer("0.2.0", "0.1.9"));
        assert!(is_newer("v1.0", "0.9.9"));
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("0.1.0-beta", "0.1.0"));
        assert!(!is_newer("мусор", "0.1.0"));
    }

    #[test]
    fn signature_covers_version_platform_and_hash() {
        let secret = hex::encode([7u8; 32]);
        let public = public_key(&secret).unwrap();
        let p = sign_package(&secret, "1.2.0", WINDOWS_SETUP, "https://x/setup.exe", b"installer").unwrap();
        verify(&public, "1.2.0", WINDOWS_SETUP, &p).unwrap();
        assert!(verify(&public, "1.3.0", WINDOWS_SETUP, &p).is_err());
        assert!(verify(&public, "1.2.0", LINUX_APPIMAGE, &p).is_err());
        let other = Package { sha256: hex::encode(Sha256::digest(b"other")), ..p.clone() };
        assert!(verify(&public, "1.2.0", WINDOWS_SETUP, &other).is_err());
        assert!(verify(&public_key(&generate_secret()).unwrap(), "1.2.0", WINDOWS_SETUP, &p).is_err());
    }

    /// Весь путь: описание по HTTP, скачивание, проверка и замена файла AppImage.
    #[test]
    fn replaces_appimage_from_a_published_release() {
        use std::io::{Read, Write};
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", server.local_addr().unwrap());
        let secret = generate_secret();
        let package = sign_package(&secret, "9.9.9", LINUX_APPIMAGE, &format!("{base}/app"), b"new app").unwrap();
        let release = Release { version: "9.9.9".into(), notes: String::new(), files: [(LINUX_APPIMAGE.to_string(), package)].into() };
        let manifest = serde_json::to_vec(&release).unwrap();
        std::thread::spawn(move || {
            for stream in server.incoming() {
                let mut stream = stream.unwrap();
                let mut request = [0u8; 2048];
                let n = stream.read(&mut request).unwrap();
                let body: &[u8] = if request[..n].starts_with(b"GET /app ") { b"new app" } else { &manifest };
                write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).unwrap();
                stream.write_all(body).unwrap();
            }
        });
        let found = check(&format!("{base}/latest.json"), "0.1.0").unwrap().expect("новая версия");
        let dir = std::env::temp_dir().join(format!("void-update-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let app = dir.join("VoidLauncher.AppImage");
        std::fs::write(&app, b"old app").unwrap();
        let file = prepare(&found, &Install::AppImage(app.clone()), &public_key(&secret).unwrap()).unwrap();
        assert_eq!(file, app);
        assert_eq!(std::fs::read(&app).unwrap(), b"new app");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
