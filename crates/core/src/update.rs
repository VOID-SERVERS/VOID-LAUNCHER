//! Автообновление лаунчера: описание релиза в JSON, проверка SHA-256 файла и подписи ed25519.
//!
//! Описание релиза (`latest.json`, канал `stable` или `beta`):
//! `{"version":"0.2.0","url":"https://…/setup.exe","sha256":"hex","signature":"hex","notes":"…"}`
//! Подписывается сам SHA-256 файла (32 байта) закрытым ключом издателя; открытый ключ вшит в лаунчер.

use anyhow::{Context, Result, bail};
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use serde::Deserialize;
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Release {
    pub version: String,
    pub url: String,
    pub sha256: String,
    pub signature: String,
    #[serde(default)]
    pub notes: String,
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

/// Проверяет подпись: `signature` (hex, 64 байта) над 32 байтами SHA-256, открытый ключ `pubkey_hex` (32 байта).
pub fn verify_signature(pubkey_hex: &str, sha256_hex: &str, signature_hex: &str) -> Result<()> {
    let key: [u8; 32] = hex::decode(pubkey_hex)?.try_into().map_err(|_| anyhow::anyhow!("ключ должен быть 32 байта"))?;
    let sig: [u8; 64] = hex::decode(signature_hex)?.try_into().map_err(|_| anyhow::anyhow!("подпись должна быть 64 байта"))?;
    let digest = hex::decode(sha256_hex)?;
    VerifyingKey::from_bytes(&key)?.verify(&digest, &Signature::from_bytes(&sig)).context("подпись обновления неверна")
}

/// Куда смотреть за обновлениями: адрес `latest.json` и открытый ключ издателя.
/// Задаются переменными `VOID_UPDATE_URL` / `VOID_UPDATE_KEY` или вшиваются при сборке релиза.
/// В адресе `{channel}` заменяется на `stable` или `beta`. Без обоих значений обновления отключены.
pub fn endpoint(channel: &str) -> Option<(String, String)> {
    let pick = |env: &str, built: Option<&str>| {
        std::env::var(env).ok().or(built.map(str::to_string)).map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
    };
    let url = pick("VOID_UPDATE_URL", option_env!("VOID_DEFAULT_UPDATE_URL"))?;
    let key = pick("VOID_UPDATE_KEY", option_env!("VOID_DEFAULT_UPDATE_KEY"))?;
    let channel = if channel == "beta" { "beta" } else { "stable" };
    Some((url.replace("{channel}", channel), key))
}

/// Запрашивает описание релиза. `None` — новой версии нет.
pub fn check(manifest_url: &str, current: &str) -> Result<Option<Release>> {
    let http = reqwest::blocking::Client::builder().timeout(std::time::Duration::from_secs(15)).build()?;
    let rel: Release = http.get(manifest_url).send()?.error_for_status()?.json()?;
    Ok(is_newer(&rel.version, current).then_some(rel))
}

/// Скачивает файл обновления в `dest`, сверяет SHA-256 и подпись. Битый файл удаляется.
pub fn download(rel: &Release, pubkey_hex: &str, dest: &std::path::Path) -> Result<()> {
    verify_signature(pubkey_hex, &rel.sha256, &rel.signature)?;
    let http = reqwest::blocking::Client::builder().timeout(std::time::Duration::from_secs(600)).build()?;
    let bytes = http.get(&rel.url).send()?.error_for_status()?.bytes()?;
    let got = hex::encode(Sha256::digest(&bytes));
    if !got.eq_ignore_ascii_case(&rel.sha256) {
        bail!("контрольная сумма обновления не совпала");
    }
    std::fs::write(dest, &bytes)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    #[test]
    fn versions_compare() {
        assert!(is_newer("0.2.0", "0.1.9"));
        assert!(is_newer("v1.0", "0.9.9"));
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("0.1.0-beta", "0.1.0"));
        assert!(!is_newer("мусор", "0.1.0"));
    }

    #[test]
    fn signature_roundtrip() {
        let sk = SigningKey::from_bytes(&[7u8; 32]);
        let digest = Sha256::digest(b"installer");
        let sig = sk.sign(&digest);
        let pk = hex::encode(sk.verifying_key().to_bytes());
        verify_signature(&pk, &hex::encode(digest), &hex::encode(sig.to_bytes())).unwrap();
        let other = hex::encode(Sha256::digest(b"other"));
        assert!(verify_signature(&pk, &other, &hex::encode(sig.to_bytes())).is_err());
    }
}
