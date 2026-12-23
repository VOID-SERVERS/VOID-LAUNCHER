//! Оформление сборки: аватарка и баннер по ссылкам из панели, обложка `.vrpg/cover.png` и изменения
//! `.vrpg/changelog.md` из ветки сборки. Каталог `.vrpg/` в манифест не входит и в каталог игры не скачивается.

use crate::api::Build;
use crate::sync::Source;
use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

const COVER_LIMIT: usize = 2 * 1024 * 1024;
const CHANGES_LIMIT: usize = 64 * 1024;
const IMAGE_LIMIT: usize = 4 * 1024 * 1024;

#[derive(Debug, Default, PartialEq, serde::Serialize)]
pub struct Extras {
    /// Адрес `file:` аватарки (или обложки из ветки); пусто, если её нет.
    pub cover: String,
    /// Адрес `file:` баннера; пусто, если его нет.
    pub banner: String,
    /// Последний раздел списка изменений обычным текстом.
    pub changes: String,
}

/// Буфер с ограничением размера: чужой источник не должен занять всю память.
struct Capped {
    data: Vec<u8>,
    limit: usize,
}

impl Write for Capped {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        if self.data.len() + b.len() > self.limit {
            return Err(std::io::Error::other("файл слишком большой"));
        }
        self.data.extend_from_slice(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn get(src: &dyn Source, path: &str, limit: usize) -> anyhow::Result<Vec<u8>> {
    let mut out = Capped { data: Vec::new(), limit };
    src.fetch(path, &mut out)?;
    Ok(out.data)
}

/// Первый раздел файла (до второго заголовка), без разметки заголовков, не длиннее восьми строк.
fn latest_section(text: &str) -> String {
    let mut out = Vec::new();
    let mut headings = 0;
    for line in text.lines() {
        if line.starts_with("## ") {
            headings += 1;
            if headings > 1 {
                break;
            }
        } else if line.starts_with("# ") {
            continue;
        }
        let line = line.trim_start_matches('#').trim();
        if !line.is_empty() {
            out.push(line.to_string());
        }
        if out.len() == 8 {
            break;
        }
    }
    out.join("\n").chars().take(600).collect()
}

/// Скачивает картинку по ссылке из панели. Это чужой сервер: без токена, только https и не больше `IMAGE_LIMIT`.
pub fn download(url: &str) -> anyhow::Result<Vec<u8>> {
    anyhow::ensure!(url.starts_with("https://"), "картинка только по https");
    let http = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(15))
        .https_only(true)
        .user_agent(concat!("vrpg-launcher/", env!("CARGO_PKG_VERSION")))
        .build()?;
    let mut response = http.get(url).send()?.error_for_status()?;
    let mut out = Capped { data: Vec::new(), limit: IMAGE_LIMIT };
    response.copy_to(&mut out)?;
    Ok(out.data)
}

fn extension(data: &[u8]) -> Option<&'static str> {
    if data.starts_with(b"\x89PNG") {
        Some("png")
    } else if data.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("jpg")
    } else {
        None
    }
}

fn short_hash(data: &[u8]) -> String {
    hex::encode(&Sha256::digest(data)[..8])
}

/// Сохранённые копии с данным началом имени.
fn saved(dir: &Path, prefix: &str) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|f| f.path())
        .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(prefix)))
        .collect()
}

/// Удаляет копии этого вида, кроме нужной.
fn prune(dir: &Path, prefix: &str, keep: Option<&Path>) {
    for old in saved(dir, prefix).iter().filter(|p| Some(p.as_path()) != keep) {
        let _ = std::fs::remove_file(old);
    }
}

/// Записывает картинку под именем с хэшем содержимого и убирает прежние. Не картинка или сбой записи —
/// остаётся то, что было сохранено раньше под этим же началом имени.
fn keep(dir: &Path, prefix: &str, data: &[u8], ext: Option<&str>) -> Option<PathBuf> {
    let file = ext.map(|ext| dir.join(format!("{prefix}{}.{ext}", short_hash(data))));
    match file {
        Some(file) if file.is_file() || (std::fs::create_dir_all(dir).is_ok() && std::fs::write(&file, data).is_ok()) => {
            prune(dir, prefix, Some(&file));
            Some(file)
        }
        _ => saved(dir, prefix).into_iter().next(),
    }
}

/// Сохранённая копия картинки по ссылке. В имени хэши ссылки и содержимого: после замены картинки путь
/// меняется (иначе окно показало бы старую из своего кэша), а без сети остаётся прежняя копия.
fn image(fetch: &dyn Fn(&str) -> anyhow::Result<Vec<u8>>, dir: &Path, kind: &str, url: &str) -> Option<PathBuf> {
    let family = format!("{kind}-");
    if url.is_empty() {
        prune(dir, &family, None);
        return None;
    }
    let prefix = format!("{family}{}-", short_hash(url.as_bytes()));
    let current = match fetch(url) {
        Ok(data) => keep(dir, &prefix, &data, extension(&data)),
        Err(_) => saved(dir, &prefix).into_iter().next(),
    };
    // копии прежней ссылки больше не нужны
    prune(dir, &family, current.as_deref());
    current
}

fn file_url(path: &Path) -> String {
    url::Url::from_file_path(path).map(String::from).unwrap_or_default()
}

/// Загружает оформление сборки. Картинки кэшируются в `cache` и видны без сети.
pub fn load(src: &dyn Source, fetch: &dyn Fn(&str) -> anyhow::Result<Vec<u8>>, cache: &Path, build: &Build) -> Extras {
    let mut e = Extras::default();
    let slug = build.slug.as_str();
    if crate::sync::safe_rel(slug).is_err() || slug.contains('/') {
        return e;
    }
    let images = cache.join(slug);
    // обложка из ветки сборки хранится так же, как картинки по ссылке: путь меняется вместе с содержимым
    let cover = match get(src, ".vrpg/cover.png", COVER_LIMIT) {
        Ok(data) => keep(&images, "cover-", &data, data.starts_with(b"\x89PNG").then_some("png")),
        // файла в ветке больше нет — убираем и сохранённую копию
        Err(err) if err.to_string().contains("404") => {
            prune(&images, "cover-", None);
            None
        }
        Err(_) => saved(&images, "cover-").into_iter().next(),
    };
    if let Some(avatar) = image(fetch, &images, "avatar", &build.avatar_url) {
        e.cover = file_url(&avatar);
    } else if let Some(cover) = cover {
        e.cover = file_url(&cover);
    }
    if let Some(banner) = image(fetch, &images, "banner", &build.banner_url) {
        e.banner = file_url(&banner);
    }
    if let Ok(data) = get(src, ".vrpg/changelog.md", CHANGES_LIMIT) {
        e.changes = latest_section(&String::from_utf8_lossy(&data));
    }
    e
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sync::Manifest;
    use std::collections::HashMap;

    struct Fake(HashMap<&'static str, Vec<u8>>);
    impl Source for Fake {
        fn manifest(&self) -> anyhow::Result<Manifest> {
            anyhow::bail!("не нужен")
        }
        fn fetch(&self, path: &str, out: &mut dyn Write) -> anyhow::Result<()> {
            out.write_all(self.0.get(path).ok_or_else(|| anyhow::anyhow!("код 404"))?)?;
            Ok(())
        }
    }

    fn build(slug: &str, avatar: &str, banner: &str) -> Build {
        serde_json::from_value(serde_json::json!({ "slug": slug, "title": "t", "avatarUrl": avatar, "bannerUrl": banner })).unwrap()
    }

    fn offline(_: &str) -> anyhow::Result<Vec<u8>> {
        anyhow::bail!("нет сети")
    }

    #[test]
    fn panel_images_are_cached_replaced_and_removed() {
        let dir = std::env::temp_dir().join(format!("void-images-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let none = Fake(HashMap::new());
        let jpeg = |_: &str| Ok(vec![0xFF, 0xD8, 0xFF, 1]);
        let png = |_: &str| Ok(b"\x89PNG....".to_vec());
        let b = build("s", "https://example.org/a", "https://example.org/b");
        let first = load(&none, &jpeg, &dir, &b);
        assert!(first.cover.ends_with(".jpg") && first.banner.ends_with(".jpg"));
        // без сети остаётся сохранённая копия, новое содержимое даёт новый путь
        assert_eq!(load(&none, &offline, &dir, &b), first);
        let second = load(&none, &png, &dir, &b);
        assert!(second.cover.ends_with(".png") && second.cover != first.cover);
        // не картинка не принимается, очищенная ссылка убирает файл
        assert_eq!(load(&none, &|_: &str| Ok(b"<html>".to_vec()), &dir, &b), second);
        assert_eq!(load(&none, &png, &dir, &build("s", "", "")), Extras::default());
        assert_eq!(std::fs::read_dir(dir.join("s")).unwrap().count(), 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn cover_is_cached_and_latest_changes_are_taken() {
        let dir = std::env::temp_dir().join(format!("void-extras-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let full = Fake(HashMap::from([
            (".vrpg/cover.png", b"\x89PNG....".to_vec()),
            (".vrpg/changelog.md", "# Изменения\n\n## 2\n- новое\n\n## 1\n- старое\n".as_bytes().to_vec()),
        ]));
        let e = load(&full, &offline, &dir, &build("void-vrpg", "", ""));
        assert!(e.cover.starts_with("file:") && e.cover.contains("cover-") && e.cover.ends_with(".png"));
        assert_eq!(e.changes, "2\n- новое");
        // обложку убрали из ветки — копия удаляется; не PNG не принимается
        assert_eq!(load(&Fake(HashMap::new()), &offline, &dir, &build("void-vrpg", "", "")), Extras::default());
        assert_eq!(load(&Fake(HashMap::from([(".vrpg/cover.png", b"<html>".to_vec())])), &offline, &dir, &build("void-vrpg", "", "")).cover, "");
        assert_eq!(load(&full, &offline, &dir, &build("../x", "", "")), Extras::default());
        let _ = std::fs::remove_dir_all(dir);
    }
}
