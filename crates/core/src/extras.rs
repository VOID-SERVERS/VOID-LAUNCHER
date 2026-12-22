//! Оформление сборки из её ветки: обложка `.vrpg/cover.png` и изменения `.vrpg/changelog.md`.
//! Каталог `.vrpg/` в манифест не входит и в каталог игры не скачивается.

use crate::sync::Source;
use std::io::Write;
use std::path::Path;

const COVER_LIMIT: usize = 2 * 1024 * 1024;
const CHANGES_LIMIT: usize = 64 * 1024;

#[derive(Debug, Default, PartialEq, serde::Serialize)]
pub struct Extras {
    /// Адрес `file:` сохранённой обложки; пусто, если её нет.
    pub cover: String,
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

/// Загружает оформление сборки. Обложка кэшируется в `cache` и видна без сети.
pub fn load(src: &dyn Source, cache: &Path, slug: &str) -> Extras {
    let mut e = Extras::default();
    if crate::sync::safe_rel(slug).is_err() || slug.contains('/') {
        return e;
    }
    let file = cache.join(format!("{slug}.png"));
    match get(src, ".vrpg/cover.png", COVER_LIMIT) {
        Ok(data) if data.starts_with(b"\x89PNG") => {
            let _ = std::fs::create_dir_all(cache);
            if std::fs::read(&file).ok().as_deref() != Some(&data[..]) {
                let _ = std::fs::write(&file, data);
            }
        }
        Ok(_) => {}
        // файла в ветке больше нет — убираем и сохранённую копию
        Err(err) if err.to_string().contains("404") => {
            let _ = std::fs::remove_file(&file);
        }
        Err(_) => {}
    }
    if file.is_file() {
        e.cover = url::Url::from_file_path(&file).map(String::from).unwrap_or_default();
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

    #[test]
    fn cover_is_cached_and_latest_changes_are_taken() {
        let dir = std::env::temp_dir().join(format!("void-extras-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let full = Fake(HashMap::from([
            (".vrpg/cover.png", b"\x89PNG....".to_vec()),
            (".vrpg/changelog.md", "# Изменения\n\n## 2\n- новое\n\n## 1\n- старое\n".as_bytes().to_vec()),
        ]));
        let e = load(&full, &dir, "void-vrpg");
        assert!(e.cover.starts_with("file:") && e.cover.ends_with("void-vrpg.png"));
        assert_eq!(e.changes, "2\n- новое");
        // обложку убрали из ветки — копия удаляется; не PNG не принимается
        assert_eq!(load(&Fake(HashMap::new()), &dir, "void-vrpg"), Extras::default());
        assert_eq!(load(&Fake(HashMap::from([(".vrpg/cover.png", b"<html>".to_vec())])), &dir, "void-vrpg").cover, "");
        assert_eq!(load(&full, &dir, "../x"), Extras::default());
        let _ = std::fs::remove_dir_all(dir);
    }
}
