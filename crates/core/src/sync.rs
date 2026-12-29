//! Файлы сборки: манифест, план синхронизации (проверка → удаление лишнего → докачка) и сама докачка.
//!
//! Раскладка источника: `manifest.json` в корне и файлы рядом по их путям из манифеста.
//! Правила панели (`Rules`) задают, что игрок может менять (`editable`: такие файлы не перезаписываются
//! и не удаляются), остальное в управляемых каталогах приводится к эталону.

use crate::api::Rules;
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct FileEntry {
    pub path: String,
    pub sha256: String,
    pub size: u64,
    /// Файл лежит не в источнике сборки, а на Modrinth: пусто для обычных файлов.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub url: String,
}

/// Откуда разрешено брать внешние файлы сборки.
pub const EXTERNAL_PREFIX: &str = "https://cdn.modrinth.com/";

/// Список внешних файлов в каталоге сборки, из которого строится манифест.
pub const EXTERNAL_FILE: &str = ".vrpg/external.json";

/// Внешний файл сборки, как он записан в [`EXTERNAL_FILE`].
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct External {
    pub path: String,
    pub url: String,
    pub sha256: String,
    pub size: u64,
    /// Проект Modrinth: по нему новая версия заменяет прежнюю.
    #[serde(default)]
    pub project: String,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct Manifest {
    pub version: u32,
    #[serde(default)]
    pub build: String,
    #[serde(default)]
    pub revision: String,
    /// Каталоги, в которых лишние файлы удаляются (например `mods`, `libraries`).
    #[serde(default)]
    pub managed: Vec<String>,
    pub files: Vec<FileEntry>,
}

/// Откуда берутся файлы.
pub trait Source {
    fn manifest(&self) -> Result<Manifest>;
    /// Пишет содержимое файла в `out`.
    fn fetch(&self, path: &str, out: &mut dyn Write) -> Result<()>;
    /// Пишет в `out` внешний файл по его адресу.
    fn fetch_external(&self, url: &str, _out: &mut dyn Write) -> Result<()> {
        bail!("этот источник не умеет качать по адресу {url}")
    }
    /// Содержимое файла из манифеста, где бы он ни лежал.
    fn fetch_entry(&self, f: &FileEntry, out: &mut dyn Write) -> Result<()> {
        if f.url.is_empty() { self.fetch(&f.path, out) } else { self.fetch_external(&f.url, out) }
    }
}

/// Источник по HTTP: `<base>/manifest.json` и `<base>/<путь>`.
pub struct HttpSource {
    base: String,
    http: reqwest::blocking::Client,
}

impl HttpSource {
    pub fn new(base: &str) -> Result<Self> {
        let http = reqwest::blocking::Client::builder()
            .user_agent(concat!("vrpg-launcher/", env!("CARGO_PKG_VERSION")))
            .timeout(std::time::Duration::from_secs(600))
            .build()?;
        Ok(Self { base: base.trim_end_matches('/').to_string(), http })
    }

    /// Адрес «сырых» файлов ветки для GitHub-репозитория; для остальных адресов `repo` используется как есть.
    pub fn raw_base(repo_url: &str, git_ref: &str) -> String {
        let r = repo_url.trim_end_matches('/').trim_end_matches(".git");
        match r.strip_prefix("https://github.com/") {
            Some(path) => format!("https://raw.githubusercontent.com/{path}/{git_ref}"),
            None => r.to_string(),
        }
    }
}

impl Source for HttpSource {
    fn manifest(&self) -> Result<Manifest> {
        let r = self.http.get(format!("{}/manifest.json", self.base)).send().context("источник сборки недоступен")?;
        if !r.status().is_success() {
            bail!("манифест сборки не получен (код {})", r.status().as_u16());
        }
        r.json().context("манифест сборки повреждён")
    }

    fn fetch(&self, path: &str, out: &mut dyn Write) -> Result<()> {
        let url = format!("{}/{}", self.base, path.split('/').map(|s| urlencode(s)).collect::<Vec<_>>().join("/"));
        let mut r = self.http.get(url).send().context("источник сборки недоступен")?;
        if !r.status().is_success() {
            bail!("файл {path} не получен (код {})", r.status().as_u16());
        }
        std::io::copy(&mut r, out)?;
        Ok(())
    }

    fn fetch_external(&self, url: &str, out: &mut dyn Write) -> Result<()> {
        if !url.starts_with(EXTERNAL_PREFIX) {
            bail!("недопустимый адрес файла в манифесте: {url}");
        }
        // без перенаправлений: иначе проверка адреса ничего не значит
        let http = reqwest::blocking::Client::builder()
            .user_agent(concat!("vrpg-launcher/", env!("CARGO_PKG_VERSION")))
            .redirect(reqwest::redirect::Policy::none())
            .timeout(std::time::Duration::from_secs(600))
            .build()?;
        let mut r = http.get(url).send().context("Modrinth недоступен")?;
        if !r.status().is_success() {
            bail!("файл с Modrinth не получен (код {})", r.status().as_u16());
        }
        std::io::copy(&mut r, out)?;
        Ok(())
    }
}

fn urlencode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// Что нужно сделать, чтобы каталог игры совпал с эталоном.
#[derive(Debug, Default, PartialEq)]
pub struct Plan {
    pub download: Vec<FileEntry>,
    pub delete: Vec<String>,
    /// Сколько существующих файлов не совпало с эталоном и будет заменено («N файлов восстановлено»).
    pub restored: usize,
    /// Файлы игрока, оставленные нетронутыми по правилам.
    pub kept: usize,
    /// Настройки игрока, в которые надо перенести изменения сборки, и ключи под замком.
    pub merge: Vec<(FileEntry, HashSet<String>)>,
    /// Настройки, уже равные версии сборки: качать нечего, но эту версию надо запомнить как прежнюю.
    pub record: Vec<String>,
}

impl Plan {
    pub fn is_clean(&self) -> bool {
        self.download.is_empty() && self.delete.is_empty()
    }
    pub fn download_bytes(&self) -> u64 {
        self.download.iter().map(|f| f.size).sum()
    }
}

/// Этапы для интерфейса.
#[derive(Debug, Clone, PartialEq)]
pub enum Progress {
    Verifying { done: usize, total: usize },
    Removing { done: usize, total: usize },
    Downloading { done_bytes: u64, total_bytes: u64, file: String },
}

/// Путь из манифеста должен быть относительным и не выходить из каталога игры.
pub fn safe_rel(p: &str) -> Result<PathBuf> {
    let norm = p.replace('\\', "/");
    if norm.is_empty() || norm.starts_with('/') || norm.contains(':') || norm.split('/').any(|s| s == ".." || s.is_empty() || s == ".") {
        bail!("недопустимый путь в манифесте: {p}");
    }
    Ok(norm.split('/').collect())
}

/// Совпадение пути с маской: `*` — любые символы кроме `/`, `**` — любые, `?` — один символ, `каталог/` — всё внутри.
pub fn glob_match(pattern: &str, path: &str) -> bool {
    let mut pat = pattern.replace('\\', "/");
    if pat.ends_with('/') {
        pat.push_str("**");
    }
    let p: Vec<char> = pat.chars().collect();
    let s: Vec<char> = path.replace('\\', "/").chars().collect();
    fn rec(p: &[char], s: &[char]) -> bool {
        match p.first() {
            None => s.is_empty(),
            Some('*') if p.get(1) == Some(&'*') => {
                let rest = &p[2..];
                (0..=s.len()).any(|i| rec(rest, &s[i..]))
            }
            Some('*') => {
                let rest = &p[1..];
                (0..=s.len()).any(|i| rec(rest, &s[i..]) && !s[..i].contains(&'/'))
            }
            Some('?') => !s.is_empty() && s[0] != '/' && rec(&p[1..], &s[1..]),
            Some(c) => s.first() == Some(c) && rec(&p[1..], &s[1..]),
        }
    }
    rec(&p, &s)
}

/// Насколько точна маска: число знаков без `*` и `?` (каталог `mods/` считается как `mods/**`).
fn specificity(patterns: &[String], rel: &str) -> Option<usize> {
    patterns.iter().filter(|p| glob_match(p, rel)).map(|p| p.chars().filter(|c| !matches!(c, '*' | '?')).count()).max()
}

/// Может ли игрок менять файл сборки: из подходящих масок побеждает самая точная, при равенстве — `locked`.
/// Действует только на файлы из манифеста — свои файлы игрока `locked` не затрагивает.
/// Те же правила считает панель (`web/static/rules.js`).
pub fn keeps_edits(rules: &Rules, rel: &str) -> bool {
    match (specificity(&rules.editable, rel), specificity(&rules.locked, rel)) {
        (Some(e), Some(l)) => e > l,
        (e, _) => e.is_some(),
    }
}

/// Каталоги, где удалять лишнее нельзя ни по какой отметке: там данные игрока.
const NEVER_CLEANED: [&str; 4] = ["saves", "screenshots", ".vrpg", ".safe-mode"];

/// Каталоги очистки из манифеста и из правил панели; корень и данные игрока отбрасываются.
pub fn managed_dirs(m: &Manifest, rules: &Rules) -> Vec<String> {
    let mut dirs: Vec<String> = m.managed.iter().chain(&rules.managed).map(|d| d.replace('\\', "/").trim_end_matches('/').to_string()).collect();
    dirs.retain(|d| safe_rel(d).is_ok() && !NEVER_CLEANED.iter().any(|n| d.split('/').next().is_some_and(|top| top.eq_ignore_ascii_case(n))));
    dirs.sort();
    dirs.dedup();
    dirs
}

pub fn is_editable(rules: &Rules, rel: &str) -> bool {
    rules.editable.iter().any(|p| glob_match(p, rel))
}

pub fn hash_file(path: &Path) -> Result<String> {
    let mut f = fs::File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex(&h.finalize()))
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub(crate) fn walk(dir: &Path, base: &Path, out: &mut Vec<String>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, base, out);
        } else if let Ok(rel) = p.strip_prefix(base) {
            out.push(rel.to_string_lossy().replace('\\', "/"));
        }
    }
}

/// Строит манифест по каталогу сборки. Ревизия — хэш списка «путь:хэш», поэтому она не зависит от git.
pub fn generate_manifest(dir: &Path, build: &str, managed: &[String]) -> Result<Manifest> {
    let mut paths = Vec::new();
    walk(dir, dir, &mut paths);
    paths.retain(|p| !p.starts_with(".vrpg/") && !p.starts_with(".git/") && p != "manifest.json");
    paths.sort();
    let mut files = Vec::new();
    for p in paths {
        let full = dir.join(safe_rel(&p)?);
        let sha = hash_file(&full)?;
        files.push(FileEntry { size: fs::metadata(&full)?.len(), path: p, sha256: sha, url: String::new() });
    }
    for e in read_external(dir)? {
        safe_rel(&e.path)?;
        if !e.url.starts_with(EXTERNAL_PREFIX) || e.sha256.len() != 64 || !e.sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
            bail!("{EXTERNAL_FILE}: неверный адрес или sha256 у {}", e.path);
        }
        if files.iter().any(|f| f.path == e.path) {
            bail!("{} есть и в каталоге сборки, и в {EXTERNAL_FILE}", e.path);
        }
        files.push(FileEntry { path: e.path, sha256: e.sha256.to_lowercase(), size: e.size, url: e.url });
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    let mut rev = Sha256::new();
    for f in &files {
        rev.update(format!("{}:{}\n", f.path, f.sha256));
    }
    Ok(Manifest { version: 1, build: build.to_string(), revision: hex(&rev.finalize())[..16].to_string(), managed: managed.to_vec(), files })
}

pub fn read_external(dir: &Path) -> Result<Vec<External>> {
    match fs::read_to_string(dir.join(EXTERNAL_FILE)) {
        Ok(text) => serde_json::from_str(text.trim_start_matches('\u{feff}')).with_context(|| format!("повреждён {EXTERNAL_FILE}")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e).with_context(|| format!("не читается {EXTERNAL_FILE}")),
    }
}

/// Сверяет каталог игры с манифестом и строит план. Ничего не меняет на диске.
pub fn plan(root: &Path, m: &Manifest, rules: &Rules, progress: &mut dyn FnMut(Progress)) -> Result<Plan> {
    let mut plan = Plan::default();
    let total = m.files.len();
    let mut known: HashSet<String> = HashSet::new();
    for (i, f) in m.files.iter().enumerate() {
        safe_rel(&f.path)?;
        let rel = f.path.replace('\\', "/");
        known.insert(rel.clone());
        progress(Progress::Verifying { done: i, total });
        let full = root.join(safe_rel(&rel)?);
        // выключенный игроком файл (`.disabled`) не скачивается заново, пока сборка разрешает его менять
        let off = crate::modrinth::disabled_path(&full);
        if !full.is_file() && off.is_file() && keeps_edits(rules, &rel) {
            known.insert(format!("{rel}.disabled"));
            plan.kept += 1;
        } else if !full.is_file() {
            plan.download.push(f.clone());
        } else if keeps_edits(rules, &rel) {
            plan.kept += 1;
            if crate::merge::mergeable(&rel) {
                let locked = locked_keys(rules, &rel);
                let base = root.join(BASE_DIR).join(safe_rel(&rel)?);
                if !base_is(&base, f)? && hash_file(&full)? == f.sha256.to_lowercase() {
                    plan.record.push(rel);
                } else if !base_is(&base, f)? || !locked.is_empty() {
                    plan.merge.push((f.clone(), locked));
                }
            }
        } else if hash_file(&full)? != f.sha256.to_lowercase() {
            plan.restored += 1;
            plan.download.push(f.clone());
        } else if crate::merge::mergeable(&rel) && !base_is(&root.join(BASE_DIR).join(safe_rel(&rel)?), f)? {
            // правила могут потом разрешить игроку менять файл: тогда без этой копии не узнать, что он менял
            plan.record.push(rel);
        }
    }
    progress(Progress::Verifying { done: total, total });
    for dir in managed_dirs(m, rules) {
        // отмеченное в панели очищается по тем же правилам, что показывает панель; каталоги самой сборки
        // не трогают то, что игроку разрешено, даже под замком на весь каталог
        let from_build = m.managed.iter().any(|d| d.trim_end_matches('/').eq_ignore_ascii_case(&dir));
        let rel = safe_rel(&dir)?;
        let mut found = Vec::new();
        walk(&root.join(&rel), root, &mut found);
        for p in found {
            let players = if from_build { is_editable(rules, &p) } else { keeps_edits(rules, &p) };
            if !known.contains(&p) && !players {
                plan.delete.push(p);
            }
        }
    }
    plan.delete.sort();
    plan.delete.dedup();
    Ok(plan)
}

/// Копии версий сборки, от которых считается, что менял игрок.
const BASE_DIR: &str = ".vrpg/base";
/// Версии сборки для файлов, где игрок и сборка поменяли одно и то же.
const CONFLICT_DIR: &str = ".vrpg/conflicts";

fn base_is(base: &Path, f: &FileEntry) -> Result<bool> {
    Ok(base.is_file() && hash_file(base)? == f.sha256.to_lowercase())
}

/// Ключи файла под замком: записи `путь#ключ` в `locked`.
fn locked_keys(rules: &Rules, rel: &str) -> HashSet<String> {
    rules.locked.iter().filter_map(|p| p.split_once('#')).filter(|(path, _)| glob_match(path, rel)).map(|(_, key)| key.to_string()).collect()
}

/// Пишет файл целиком или никак.
fn write_atomic(path: &Path, data: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    fs::write(&tmp, data)?;
    fs::rename(&tmp, path).with_context(|| format!("не удалось записать {}", path.display()))
}

/// Переносит изменения сборки в настройки игрока. Возвращает конфликты в виде `путь#ключ`.
fn merge_one(root: &Path, f: &FileEntry, locked: &HashSet<String>, src: &dyn Source) -> Result<Vec<String>> {
    let rel = safe_rel(&f.path)?;
    let full = root.join(&rel);
    let base_path = root.join(BASE_DIR).join(&rel);
    let base = fs::read(&base_path).ok();
    let theirs = match &base {
        Some(data) if hex(&Sha256::digest(data)) == f.sha256.to_lowercase() => data.clone(),
        _ => {
            let mut data = Vec::new();
            src.fetch_entry(f, &mut data).with_context(|| format!("не удалось скачать {}", f.path))?;
            if hex(&Sha256::digest(&data)) != f.sha256.to_lowercase() {
                bail!("контрольная сумма {} не совпала", f.path);
            }
            data
        }
    };
    let ours = fs::read(&full)?;
    let (Ok(ours_text), Ok(theirs_text)) = (std::str::from_utf8(&ours), std::str::from_utf8(&theirs)) else { bail!("файл не в UTF-8") };
    let base_text = base.as_deref().and_then(|b| std::str::from_utf8(b).ok());
    // не разобрался — файл игрока остаётся как есть, а база не меняется
    let Some(merged) = crate::merge::merge(&f.path, base_text, ours_text, theirs_text, locked) else { bail!("файл не разобрать") };
    if merged.text.as_bytes() != ours.as_slice() {
        write_atomic(&full, merged.text.as_bytes())?;
    }
    if !merged.conflicts.is_empty() {
        write_atomic(&root.join(CONFLICT_DIR).join(&rel), &theirs)?;
    }
    write_atomic(&base_path, &theirs)?;
    Ok(merged.conflicts.iter().map(|key| format!("{}#{key}", f.path)).collect())
}

/// Что вышло при слиянии настроек.
#[derive(Debug, Default, PartialEq)]
pub struct Merges {
    /// `путь#ключ`: поменяли и игрок, и сборка, оставлено значение игрока.
    pub conflicts: Vec<String>,
    /// Файлы, оставленные как есть: не разобрались или не скачались.
    pub skipped: Vec<String>,
}

/// Выполняет план: удаляет лишнее и докачивает недостающее с проверкой хэша.
pub fn apply(root: &Path, plan: &Plan, src: &dyn Source, progress: &mut dyn FnMut(Progress)) -> Result<Merges> {
    let total = plan.delete.len();
    for (i, rel) in plan.delete.iter().enumerate() {
        progress(Progress::Removing { done: i, total });
        let full = root.join(safe_rel(rel)?);
        match fs::remove_file(&full) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e).with_context(|| format!("не удалось удалить {rel}")),
        }
    }
    progress(Progress::Removing { done: total, total });

    let total_bytes = plan.download_bytes();
    let mut done_bytes = 0u64;
    for f in &plan.download {
        progress(Progress::Downloading { done_bytes, total_bytes, file: f.path.clone() });
        let full = root.join(safe_rel(&f.path)?);
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent)?;
        }
        let part = full.with_extension(format!("{}.part", full.extension().and_then(|e| e.to_str()).unwrap_or("")));
        let mut last = None;
        for _attempt in 0..3 {
            match download_one(src, f, &part) {
                Ok(()) => {
                    last = None;
                    break;
                }
                Err(e) => last = Some(e),
            }
        }
        if let Some(e) = last {
            let _ = fs::remove_file(&part);
            return Err(e).with_context(|| format!("не удалось скачать {}", f.path));
        }
        if full.exists() {
            fs::remove_file(&full)?;
        }
        fs::rename(&part, &full)?;
        if crate::merge::mergeable(&f.path) {
            write_atomic(&root.join(BASE_DIR).join(safe_rel(&f.path)?), &fs::read(&full)?)?;
        }
        done_bytes += f.size;
    }
    progress(Progress::Downloading { done_bytes, total_bytes, file: String::new() });
    for path in &plan.record {
        let rel = safe_rel(path)?;
        write_atomic(&root.join(BASE_DIR).join(&rel), &fs::read(root.join(&rel))?)?;
    }
    let mut merges = Merges::default();
    for (f, locked) in &plan.merge {
        // настройки игрока — не причина не пустить в игру: не вышло сейчас, перенесётся в следующий раз
        match merge_one(root, f, locked, src) {
            Ok(conflicts) => merges.conflicts.extend(conflicts),
            Err(e) => merges.skipped.push(format!("{} ({e:#})", f.path)),
        }
    }
    Ok(merges)
}

struct HashingWriter<W: Write> {
    inner: W,
    hasher: Sha256,
}

impl<W: Write> Write for HashingWriter<W> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.hasher.update(&buf[..n]);
        Ok(n)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

fn download_one(src: &dyn Source, f: &FileEntry, part: &Path) -> Result<()> {
    let mut w = HashingWriter { inner: fs::File::create(part)?, hasher: Sha256::new() };
    src.fetch_entry(f, &mut w)?;
    w.flush()?;
    let got = hex(&w.hasher.finalize());
    if got != f.sha256.to_lowercase() {
        bail!("контрольная сумма не совпала");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    struct MemSource(HashMap<String, Vec<u8>>);
    impl Source for MemSource {
        fn manifest(&self) -> Result<Manifest> {
            unreachable!()
        }
        fn fetch(&self, path: &str, out: &mut dyn Write) -> Result<()> {
            out.write_all(self.0.get(path).ok_or_else(|| anyhow::anyhow!("нет файла"))?)?;
            Ok(())
        }
    }

    fn entry(path: &str, data: &[u8]) -> FileEntry {
        FileEntry { path: path.into(), sha256: hex(&Sha256::digest(data)), size: data.len() as u64, url: String::new() }
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("vrpg-sync-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn globs() {
        assert!(glob_match("options.txt", "options.txt"));
        assert!(glob_match("config/*.toml", "config/a.toml"));
        assert!(!glob_match("config/*.toml", "config/sub/a.toml"));
        assert!(glob_match("config/**", "config/sub/a.toml"));
        assert!(glob_match("resourcepacks/", "resourcepacks/x/y.png"));
        assert!(glob_match("mods/user-?.jar", "mods/user-1.jar"));
        assert!(!glob_match("mods/user-?.jar", "mods/user-12.jar"));
    }

    /// Те же случаи проверяются в панели (`web/static/rules.js`).
    #[test]
    fn most_specific_rule_wins() {
        let v = |s: &[&str]| s.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let rules = Rules { editable: v(&["config/**", "mods/user_*.jar", "kubejs/a.js", "options.txt"]), locked: v(&["config/core/**", "mods/**", "kubejs/**", "options.txt", "config/core/x.toml#a.b"]), ..Default::default() };
        for (path, keeps) in [
            ("config/a.toml", true),
            ("config/core/x.toml", false),
            ("mods/sodium.jar", false),
            ("mods/user_map.jar", true),
            ("kubejs/a.js", true),
            ("kubejs/b.js", false),
            ("options.txt", false),
            ("other.txt", false),
        ] {
            assert_eq!(keeps_edits(&rules, path), keeps, "{path}");
        }
    }

    #[test]
    fn panel_can_add_cleaned_folders_but_not_player_data() {
        let m = Manifest { version: 1, build: "b".into(), revision: "r".into(), managed: vec!["mods".into()], files: vec![] };
        let rules = Rules { managed: ["kubejs/", "saves", "Screenshots/x", "", ".", "./saves", "..", ".vrpg", "mods"].map(String::from).to_vec(), ..Default::default() };
        assert_eq!(managed_dirs(&m, &rules), vec!["kubejs", "mods"]);
    }

    #[test]
    fn player_settings_receive_build_changes() {
        let root = tmp("merge");
        let manifest = |data: &[u8]| Manifest { version: 1, build: "b".into(), revision: "r".into(), managed: vec![], files: vec![entry("options.txt", data)] };
        let source = |data: &[u8]| MemSource(HashMap::from([("options.txt".to_string(), data.to_vec())]));
        let run = |data: &[u8], rules: &Rules| {
            let p = plan(&root, &manifest(data), rules, &mut |_| {}).unwrap();
            let conflicts = apply(&root, &p, &source(data), &mut |_| {}).unwrap().conflicts;
            (fs::read_to_string(root.join("options.txt")).unwrap(), conflicts)
        };
        let rules = Rules { editable: vec!["options.txt".into()], ..Default::default() };
        assert_eq!(run(b"fov:1\ngamma:1\n", &rules).0, "fov:1\ngamma:1\n");
        fs::write(root.join("options.txt"), "fov:9\ngamma:1\n").unwrap();
        let (text, conflicts) = run(b"fov:2\ngamma:2\n", &rules);
        assert_eq!((text.as_str(), conflicts), ("fov:9\ngamma:2\n", vec!["options.txt#fov".to_string()]));
        assert_eq!(fs::read_to_string(root.join(".vrpg/conflicts/options.txt")).unwrap(), "fov:2\ngamma:2\n");
        // применённую версию повторно не качают и не сливают
        assert!(plan(&root, &manifest(b"fov:2\ngamma:2\n"), &rules, &mut |_| {}).unwrap().merge.is_empty());
        // замок на строке возвращает значение сборки и без новой версии
        let locked = Rules { locked: vec!["options.txt#fov".into()], ..rules.clone() };
        assert_eq!(run(b"fov:2\ngamma:2\n", &locked).0, "fov:2\ngamma:2\n");
        let _ = fs::remove_dir_all(root);
    }

    fn sync_text(root: &Path, data: &str, rules: &Rules) -> (String, Merges) {
        let m = Manifest { version: 1, build: "b".into(), revision: "r".into(), managed: vec![], files: vec![entry("options.txt", data.as_bytes())] };
        let src = MemSource(HashMap::from([("options.txt".to_string(), data.as_bytes().to_vec())]));
        let p = plan(root, &m, rules, &mut |_| {}).unwrap();
        let merges = apply(root, &p, &src, &mut |_| {}).unwrap();
        (fs::read_to_string(root.join("options.txt")).unwrap(), merges)
    }

    #[test]
    fn file_already_equal_to_build_is_remembered_as_base() {
        let root = tmp("record");
        let rules = Rules { editable: vec!["options.txt".into()], ..Default::default() };
        // установка без базы, файл не тронут
        fs::write(root.join("options.txt"), "a:1\n").unwrap();
        sync_text(&root, "a:1\n", &rules);
        assert_eq!(sync_text(&root, "a:2\n", &rules).0, "a:2\n");
        // игрок сам поставил то же, что пришло в новой версии
        fs::write(root.join("options.txt"), "a:3\n").unwrap();
        sync_text(&root, "a:3\n", &rules);
        let (text, merges) = sync_text(&root, "a:4\n", &rules);
        assert_eq!((text.as_str(), merges), ("a:4\n", Merges::default()));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn folder_ticked_in_panel_follows_the_most_specific_rule() {
        let root = tmp("ticked");
        fs::create_dir_all(root.join("config/core")).unwrap();
        fs::write(root.join("config/core/extra.toml"), "x").unwrap();
        fs::write(root.join("config/mine.toml"), "x").unwrap();
        let m = Manifest { version: 1, build: "b".into(), revision: "r".into(), managed: vec![], files: vec![] };
        let rules = Rules { editable: vec!["config/**".into()], locked: vec!["config/core/**".into()], managed: vec!["config".into()], ..Default::default() };
        assert_eq!(plan(&root, &m, &rules, &mut |_| {}).unwrap().delete, vec!["config/core/extra.toml"]);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn unsafe_paths_rejected() {
        for p in ["../x", "/etc/passwd", "C:/x", "a/../b", "a//b", "", "./a"] {
            assert!(safe_rel(p).is_err(), "{p}");
        }
        assert!(safe_rel("mods/a.jar").is_ok());
    }

    #[test]
    fn plan_and_apply_restore_everything() {
        let root = tmp("full");
        let good = b"good-mod".to_vec();
        let core = b"core".to_vec();
        let m = Manifest {
            version: 1,
            build: "b".into(),
            revision: "r".into(),
            managed: vec!["mods".into()],
            files: vec![entry("mods/good.jar", &good), entry("mods/core.jar", &core), entry("options.txt", b"default")],
        };
        let rules = Rules { editable: vec!["options.txt".into(), "mods/user-*.jar".into()], ..Default::default() };
        fs::create_dir_all(root.join("mods")).unwrap();
        fs::write(root.join("mods/good.jar"), b"tampered").unwrap(); // изменён
        fs::write(root.join("mods/cheat.jar"), b"x").unwrap(); // лишний
        fs::write(root.join("mods/user-extra.jar"), b"mine").unwrap(); // разрешённый свой
        fs::write(root.join("options.txt"), b"my options").unwrap(); // правка игрока
        // mods/core.jar отсутствует

        let mut stages = Vec::new();
        let p = plan(&root, &m, &rules, &mut |s| stages.push(s)).unwrap();
        assert_eq!(p.restored, 1);
        assert_eq!(p.kept, 1);
        assert_eq!(p.delete, vec!["mods/cheat.jar".to_string()]);
        let names: Vec<_> = p.download.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(names, vec!["mods/good.jar", "mods/core.jar"]);
        assert!(matches!(stages.last(), Some(Progress::Verifying { done: 3, total: 3 })));

        let src = MemSource(HashMap::from([("mods/good.jar".to_string(), good), ("mods/core.jar".to_string(), core)]));
        let mut seen = Vec::new();
        apply(&root, &p, &src, &mut |s| seen.push(s)).unwrap();
        assert!(matches!(seen.last(), Some(Progress::Downloading { done_bytes: 12, total_bytes: 12, .. })));
        assert!(!root.join("mods/cheat.jar").exists());
        assert_eq!(fs::read(root.join("mods/good.jar")).unwrap(), b"good-mod");
        assert_eq!(fs::read(root.join("options.txt")).unwrap(), b"my options");
        assert!(root.join("mods/user-extra.jar").exists());
        // после применения план пуст (это и есть постпроверка)
        assert!(plan(&root, &m, &rules, &mut |_| {}).unwrap().is_clean());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn bad_hash_from_source_is_rejected_and_nothing_left() {
        let root = tmp("badhash");
        let f = entry("mods/a.jar", b"expected");
        let p = Plan { download: vec![f], ..Default::default() };
        let src = MemSource(HashMap::from([("mods/a.jar".to_string(), b"substituted".to_vec())]));
        assert!(apply(&root, &p, &src, &mut |_| {}).is_err());
        assert!(!root.join("mods/a.jar").exists());
        assert!(fs::read_dir(root.join("mods")).unwrap().next().is_none(), "остался .part");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn generated_manifest_matches_directory_and_changes_with_content() {
        let root = tmp("gen");
        fs::create_dir_all(root.join("mods")).unwrap();
        fs::write(root.join("mods/a.jar"), b"a").unwrap();
        fs::write(root.join("launch.json"), b"{}").unwrap();
        fs::write(root.join("manifest.json"), b"old").unwrap();
        let m1 = generate_manifest(&root, "t", &["mods".to_string()]).unwrap();
        assert_eq!(m1.files.len(), 2, "manifest.json не входит в манифест");
        assert!(plan(&root, &m1, &Rules::default(), &mut |_| {}).unwrap().is_clean());
        fs::write(root.join("mods/a.jar"), b"b").unwrap();
        let m2 = generate_manifest(&root, "t", &["mods".to_string()]).unwrap();
        assert_ne!(m1.revision, m2.revision);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn external_files_enter_the_manifest_and_download_by_url() {
        let dir = tmp("external-src");
        fs::create_dir_all(dir.join(".vrpg")).unwrap();
        fs::write(dir.join("a.txt"), b"a").unwrap();
        let url = format!("{EXTERNAL_PREFIX}data/x/m.jar");
        let list = vec![External { path: "mods/m.jar".into(), url: url.clone(), sha256: hex(&Sha256::digest(b"mod")), size: 3, project: "x".into() }];
        fs::write(dir.join(EXTERNAL_FILE), serde_json::to_string(&list).unwrap()).unwrap();
        let m = generate_manifest(&dir, "t", &["mods".to_string()]).unwrap();
        assert_eq!(m.files.iter().map(|f| (f.path.as_str(), f.url.as_str())).collect::<Vec<_>>(), vec![("a.txt", ""), ("mods/m.jar", url.as_str())]);
        assert!(!serde_json::to_string(&m.files[0]).unwrap().contains("url"), "обычные записи не меняются");

        struct Ext(String);
        impl Source for Ext {
            fn manifest(&self) -> Result<Manifest> {
                unreachable!()
            }
            fn fetch(&self, path: &str, out: &mut dyn Write) -> Result<()> {
                assert_eq!(path, "a.txt", "внешний файл не должен запрашиваться из репозитория");
                Ok(out.write_all(b"a")?)
            }
            fn fetch_external(&self, got: &str, out: &mut dyn Write) -> Result<()> {
                assert_eq!(got, self.0);
                Ok(out.write_all(b"mod")?)
            }
        }
        let root = tmp("external-game");
        let p = plan(&root, &m, &Rules::default(), &mut |_| {}).unwrap();
        apply(&root, &p, &Ext(url), &mut |_| {}).unwrap();
        assert_eq!(fs::read(root.join("mods/m.jar")).unwrap(), b"mod");
        assert!(HttpSource::new("https://p").unwrap().fetch_external("https://evil.example/m.jar", &mut Vec::new()).is_err());
        let _ = fs::remove_dir_all(dir);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn raw_base_for_github() {
        assert_eq!(
            HttpSource::raw_base("https://github.com/VOID-SERVERS/VOID-VRPG-Builds.git", "void-vrpg"),
            "https://raw.githubusercontent.com/VOID-SERVERS/VOID-VRPG-Builds/void-vrpg"
        );
    }
}
