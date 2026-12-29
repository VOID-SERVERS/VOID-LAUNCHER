//! Modrinth: поиск модов, ресурспаков и шейдеров, проверка совместимости со сборкой, зависимости,
//! установка с проверкой хэша и учёт установленного.
//!
//! Файлы игрока кладутся в разрешённые места: моды как `mods/user_<имя>.jar`, ресурспаки и шейдеры в свои каталоги.
//! Лаунчер добавляет эти маски к правилам сборки (`sync::with_user_areas`), поэтому они не считаются лишними.

use crate::api::Rules;
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha512};
use std::collections::HashSet;
use std::path::Path;
use std::time::Duration;

const DEFAULT_BASE: &str = "https://api.modrinth.com/v2";
const CONTENT_FILE: &str = ".vrpg/content.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Mod,
    ResourcePack,
    Shader,
}

impl Kind {
    pub fn parse(s: &str) -> Option<Kind> {
        match s {
            "mod" => Some(Kind::Mod),
            "resourcepack" => Some(Kind::ResourcePack),
            "shader" => Some(Kind::Shader),
            _ => None,
        }
    }
    pub fn project_type(self) -> &'static str {
        match self {
            Kind::Mod => "mod",
            Kind::ResourcePack => "resourcepack",
            Kind::Shader => "shader",
        }
    }
    pub fn dir(self) -> &'static str {
        match self {
            Kind::Mod => "mods",
            Kind::ResourcePack => "resourcepacks",
            Kind::Shader => "shaderpacks",
        }
    }
}

/// Маски, которые игрок может менять независимо от сборки: его контент, настройки, сохранения.
pub fn with_user_areas(mut rules: Rules) -> Rules {
    for p in ["mods/user_*.jar", "mods/user_*.jar.disabled", "resourcepacks/**", "shaderpacks/**", "saves/**", "screenshots/**", "logs/**", "crash-reports/**", "options.txt", "servers.dat"] {
        if !rules.editable.iter().any(|e| e == p) {
            rules.editable.push(p.to_string());
        }
    }
    rules
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct Hit {
    pub project_id: String,
    pub slug: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub icon_url: Option<String>,
    #[serde(default)]
    pub downloads: u64,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub versions: Vec<String>,
    #[serde(default)]
    pub categories: Vec<String>,
    /// Заполняется лаунчером: путь к иконке в формате PNG (WebP из Modrinth конвертируется и кэшируется).
    #[serde(default)]
    pub icon_path: String,
    /// Заполняется лаунчером: подходит ли проект версии и загрузчику сборки.
    #[serde(default)]
    pub compatible: bool,
    /// Заполняется лаунчером: запрещён правилами сборки.
    #[serde(default)]
    pub banned: bool,
    /// Заполняется лаунчером: уже есть в сборке или поставлен игроком.
    #[serde(default)]
    pub installed: bool,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct SearchResult {
    pub hits: Vec<Hit>,
    /// Сколько всего нашлось на Modrinth: для кнопки «Показать ещё».
    #[serde(default, rename(deserialize = "total_hits"))]
    pub total: u64,
}

/// Страница проекта для просмотра в окне установки.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Page {
    pub id: String,
    pub slug: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    /// Полное описание в Markdown, уже без картинок и HTML.
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub project_type: String,
    #[serde(default)]
    pub downloads: u64,
    #[serde(default)]
    pub followers: u64,
    #[serde(default)]
    pub categories: Vec<String>,
    #[serde(default)]
    pub loaders: Vec<String>,
    #[serde(default)]
    pub game_versions: Vec<String>,
    #[serde(default)]
    pub client_side: String,
    #[serde(default)]
    pub server_side: String,
    #[serde(default)]
    pub updated: String,
    #[serde(default)]
    pub icon_url: Option<String>,
    #[serde(default, skip_serializing)]
    pub gallery: Vec<Picture>,
    /// Пути к скачанным картинкам галереи (PNG в кэше).
    #[serde(default)]
    pub pictures: Vec<String>,
    #[serde(default)]
    pub icon_path: String,
    #[serde(default)]
    pub compatible: bool,
    #[serde(default)]
    pub banned: bool,
    #[serde(default)]
    pub installed: bool,
    /// Версии, подходящие сборке, новые сверху (заполняет лаунчер; `versions` в ответе Modrinth — это другое).
    #[serde(default, skip_deserializing)]
    pub choices: Vec<PageVersion>,
    /// Сборка закрепила этот мод: ставить и менять версии нельзя.
    #[serde(default, skip_deserializing)]
    pub locked: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct PageVersion {
    pub id: String,
    pub version: String,
    pub channel: String,
    pub date: String,
    /// Путь уже скачанного файла этой версии или пусто.
    pub path: String,
    /// Эта версия сейчас включена.
    pub active: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Picture {
    pub url: String,
    #[serde(default)]
    pub featured: bool,
    #[serde(default)]
    pub ordering: i64,
}

/// Убирает из описания картинки и HTML: окно не должно само ходить по чужим адресам из текста автора.
pub fn plain_markdown(body: &str) -> String {
    let chars: Vec<char> = body.chars().take(30_000).collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        // HTML: теги и комментарии
        if c == '<' && chars.get(i + 1).is_some_and(|n| n.is_ascii_alphabetic() || *n == '/' || *n == '!') {
            let comment = chars[i..].starts_with(&['<', '!', '-', '-']);
            let end = (i + 1..chars.len()).find(|&j| chars[j] == '>' && (!comment || chars[..j].ends_with(&['-', '-'])));
            if let Some(end) = end {
                let tag: String = chars[i + 1..end].iter().collect::<String>().to_ascii_lowercase();
                if tag.starts_with("br") || tag.starts_with("/p") || tag.starts_with("/h") || tag.starts_with("/div") {
                    out.push('\n');
                }
                i = end + 1;
                continue;
            }
        }
        // `![подпись](адрес)` и `![подпись][метка]`
        if c == '!' && chars.get(i + 1) == Some(&'[') {
            if let Some(close) = (i + 2..chars.len()).find(|&j| chars[j] == ']') {
                let until = match chars.get(close + 1) {
                    Some('(') => Some(')'),
                    Some('[') => Some(']'),
                    _ => None,
                };
                if let Some(until) = until {
                    if let Some(end) = (close + 2..chars.len()).find(|&j| chars[j] == until) {
                        i = end + 1;
                        continue;
                    }
                }
            }
            // незаконченная запись: без `!` она не станет картинкой
            i += 1;
            continue;
        }
        out.push(c);
        i += 1;
    }
    // ссылки, от которых остался один адрес (значки-кнопки)
    while let Some(start) = out.find("[](") {
        let Some(len) = out[start..].find(')') else { break };
        out.replace_range(start..=start + len, "");
    }
    out
}

/// Отбор на боковой панели поиска.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Filter {
    /// Нужны все отмеченные категории сразу.
    pub categories: Vec<String>,
    /// `relevance`, `downloads`, `follows`, `newest`, `updated`; пусто — по смыслу запроса.
    pub sort: String,
    /// Только то, что подходит версии и загрузчику сборки.
    pub compatible: bool,
    /// Только моды, которые не нужно ставить на сервер.
    pub client_only: bool,
    /// Не показывать то, что уже есть.
    pub hide_installed: bool,
}

fn facets(kind: Kind, mc: &str, loader: &str, f: &Filter, have: &HashSet<String>) -> String {
    let mut all = vec![vec![format!("project_type:{}", kind.project_type())]];
    if f.compatible && !mc.is_empty() {
        all.push(vec![format!("versions:{mc}")]);
    }
    if kind == Kind::Mod {
        // у шейдеров и ресурспаков вместо загрузчика сборки свои (iris, optifine, minecraft)
        if f.compatible && !loader.is_empty() && loader != "vanilla" {
            all.push(vec![format!("categories:{loader}")]);
        }
        if f.client_only {
            all.push(vec!["server_side:unsupported".into(), "server_side:optional".into()]);
        }
    }
    all.extend(f.categories.iter().map(|c| vec![format!("categories:{c}")]));
    // отсеивает сам Modrinth: тогда счёт и «Показать ещё» остаются верными
    if f.hide_installed {
        let mut ids: Vec<&String> = have.iter().collect();
        ids.sort();
        all.extend(ids.into_iter().map(|id| vec![format!("project_id!={id}")]));
    }
    serde_json::to_string(&all).unwrap_or_default()
}

#[derive(Debug, Clone, Deserialize)]
pub struct Hashes {
    #[serde(default)]
    pub sha512: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct VFile {
    pub url: String,
    pub filename: String,
    #[serde(default)]
    pub primary: bool,
    #[serde(default)]
    pub size: u64,
    pub hashes: Hashes,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Dep {
    pub project_id: Option<String>,
    pub dependency_type: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Version {
    pub id: String,
    pub project_id: String,
    #[serde(default)]
    pub version_number: String,
    #[serde(default)]
    pub version_type: String,
    #[serde(default)]
    pub date_published: String,
    #[serde(default)]
    pub game_versions: Vec<String>,
    #[serde(default)]
    pub loaders: Vec<String>,
    pub files: Vec<VFile>,
    #[serde(default)]
    pub dependencies: Vec<Dep>,
}

#[derive(Debug, Deserialize)]
struct Project {
    title: String,
    slug: String,
}

/// Краткие сведения о проекте.
#[derive(Debug, Deserialize)]
pub struct Summary {
    pub id: String,
    pub slug: String,
    pub title: String,
}

/// Один шаг установки: что скачать и куда положить.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Planned {
    pub project_id: String,
    pub slug: String,
    pub title: String,
    pub version_id: String,
    pub version: String,
    pub kind: Kind,
    /// Относительный путь установленного файла.
    pub path: String,
    pub url: String,
    pub size: u64,
    pub sha512: String,
    /// Установка как зависимость другого проекта.
    pub dependency: bool,
    #[serde(default)]
    pub date: String,
    /// Обновление: прежний файл проекта удаляется. Иначе он остаётся выключенным, чтобы можно было вернуться.
    #[serde(default)]
    pub replace: bool,
}

/// Запись об установленном контенте.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Installed {
    pub project_id: String,
    pub slug: String,
    pub title: String,
    pub version: String,
    pub kind: Kind,
    pub path: String,
    #[serde(default)]
    pub date: String,
    /// Выключен игроком (вычисляется по файлу, не хранится).
    #[serde(default, skip_deserializing)]
    pub disabled: bool,
}

pub struct Modrinth {
    /// Версии, запрещённые сборкой: их нет ни в списках, ни в планах установки.
    blocked: HashSet<String>,
    base: String,
    http: reqwest::blocking::Client,
}

impl Modrinth {
    pub fn new() -> Result<Self> {
        Self::with_base(DEFAULT_BASE)
    }

    pub fn with_base(base: &str) -> Result<Self> {
        // Modrinth требует понятный User-Agent с контактом проекта
        let http = reqwest::blocking::Client::builder()
            .user_agent(concat!("VOID-Servers/vrpg-launcher/", env!("CARGO_PKG_VERSION"), " (contact@encdev.uk)"))
            .timeout(Duration::from_secs(30))
            .build()?;
        Ok(Self { blocked: HashSet::new(), base: base.trim_end_matches('/').to_string(), http })
    }

    pub fn blocking(mut self, rules: &Rules) -> Self {
        self.blocked = rules.banned_versions.iter().map(|v| v.id.clone()).collect();
        self
    }

    fn get<T: serde::de::DeserializeOwned>(&self, path: &str, query: &[(&str, String)]) -> Result<T> {
        let r = self.http.get(format!("{}{}", self.base, path)).query(query).send().context("Modrinth недоступен")?;
        if r.status().as_u16() == 429 {
            bail!("Modrinth просит подождать: слишком много запросов");
        }
        if !r.status().is_success() {
            bail!("Modrinth вернул ошибку {}", r.status().as_u16());
        }
        r.json().context("некорректный ответ Modrinth")
    }

    /// Ищет проекты. Совместимость определяется по версиям и категориям (загрузчику) самого проекта.
    #[allow(clippy::too_many_arguments)]
    pub fn search(&self, kind: Kind, query: &str, mc: &str, loader: &str, banned: &[String], offset: u32, filter: &Filter, have: &HashSet<String>) -> Result<SearchResult> {
        let facets = facets(kind, mc, loader, filter, have);
        let sort = match filter.sort.as_str() {
            s @ ("relevance" | "downloads" | "follows" | "newest" | "updated") => s,
            _ if query.is_empty() => "downloads",
            _ => "relevance",
        };
        let mut res: SearchResult = self.get(
            "/search",
            &[("query", query.to_string()), ("facets", facets), ("limit", "20".into()), ("offset", offset.to_string()), ("index", sort.into())],
        )?;
        for h in &mut res.hits {
            let version_ok = h.versions.iter().any(|v| v == mc);
            let loader_ok = kind != Kind::Mod || loader.is_empty() || loader == "vanilla" || h.categories.iter().any(|c| c == loader);
            h.compatible = version_ok && loader_ok;
            h.banned = is_banned(banned, &h.project_id, &h.slug);
            if h.banned {
                h.compatible = false;
            }
        }
        Ok(res)
    }

    /// Страница проекта. Значок и картинки галереи складываются в кэш как PNG.
    pub fn page(&self, project: &str, mc: &str, loader: &str, banned: &[String], cache: &Path) -> Result<Page> {
        if project.is_empty() || !project.chars().all(|c| c.is_ascii_alphanumeric() || "-_".contains(c)) {
            bail!("неверный идентификатор проекта");
        }
        let mut page: Page = self.get(&format!("/project/{project}"), &[])?;
        page.body = plain_markdown(&page.body);
        let loader_ok = page.project_type != "mod" || loader.is_empty() || loader == "vanilla" || page.loaders.iter().any(|l| l == loader);
        page.banned = is_banned(banned, &page.id, &page.slug);
        page.compatible = !page.banned && loader_ok && page.game_versions.iter().any(|v| v == mc);
        page.gallery.sort_by_key(|p| (!p.featured, p.ordering));
        let _ = std::fs::create_dir_all(cache);
        page.icon_path = page.icon_url.as_deref().and_then(|u| self.cache_picture(u, cache, 1_000_000)).unwrap_or_default();
        let urls: Vec<String> = page.gallery.iter().take(6).map(|p| p.url.clone()).collect();
        page.pictures = std::thread::scope(|s| {
            let tasks: Vec<_> = urls.iter().map(|u| s.spawn(|| self.cache_picture(u, cache, 8_000_000))).collect();
            tasks.into_iter().filter_map(|t| t.join().ok().flatten()).collect()
        });
        Ok(page)
    }

    /// Картинка с Modrinth в кэш; чужие адреса и слишком большие файлы пропускаются.
    fn cache_picture(&self, url: &str, dir: &Path, limit: usize) -> Option<String> {
        if !url.starts_with("https://cdn.modrinth.com/") {
            return None;
        }
        let key: String = Sha512::digest(url.as_bytes()).iter().take(8).map(|b| format!("{b:02x}")).collect();
        let path = dir.join(format!("{key}.png"));
        if !path.exists() {
            let bytes = self.http.get(url).send().ok()?.error_for_status().ok()?.bytes().ok()?;
            if bytes.len() > limit {
                return None;
            }
            std::fs::write(&path, to_png(&bytes).ok()?).ok()?;
        }
        Some(path.to_string_lossy().into_owned())
    }

    /// Скачивает иконки результатов поиска и кладёт в кэш как PNG: Qt без плагина WebP их не показал бы.
    pub fn cache_icons(&self, hits: &mut [Hit], dir: &Path) {
        let _ = std::fs::create_dir_all(dir);
        std::thread::scope(|s| {
            for h in hits.iter_mut() {
                let Some(url) = h.icon_url.clone().filter(|u| u.starts_with("https://")) else { continue };
                let key: String = Sha512::digest(url.as_bytes()).iter().take(8).map(|b| format!("{b:02x}")).collect();
                let path = dir.join(format!("{key}.png"));
                let http = self.http.clone();
                s.spawn(move || {
                    if !path.exists() {
                        let Ok(r) = http.get(&url).send() else { return };
                        let Ok(bytes) = r.bytes() else { return };
                        if bytes.len() > 1_000_000 {
                            return;
                        }
                        let Ok(png) = to_png(&bytes) else { return };
                        let _ = std::fs::write(&path, png);
                    }
                    if path.exists() {
                        h.icon_path = path.to_string_lossy().into_owned();
                    }
                });
            }
        });
    }

    /// Версии проекта, подходящие сборке, новые сверху.
    pub fn versions(&self, kind: Kind, project: &str, mc: &str, loader: &str) -> Result<Vec<Version>> {
        let mut q = vec![("game_versions", format!("[\"{mc}\"]"))];
        if kind == Kind::Mod && !loader.is_empty() && loader != "vanilla" {
            q.push(("loaders", format!("[\"{loader}\"]")));
        }
        let mut versions: Vec<Version> = self.get(&format!("/project/{project}/version"), &q)?;
        versions.retain(|v| !self.blocked.contains(&v.id));
        versions.sort_by(|a, b| b.date_published.cmp(&a.date_published));
        Ok(versions)
    }

    /// Лучшая подходящая версия проекта: релизы предпочтительнее бета-версий.
    pub fn best_version(&self, kind: Kind, project: &str, mc: &str, loader: &str) -> Result<Option<Version>> {
        let versions = self.versions(kind, project, mc, loader)?;
        Ok(versions.iter().find(|v| v.version_type == "release").or_else(|| versions.first()).cloned())
    }

    /// Какие версии соответствуют файлам с такими sha512.
    pub fn version_files(&self, hashes: &[String]) -> Result<std::collections::HashMap<String, Version>> {
        let r = self.http.post(format!("{}/version_files", self.base)).json(&serde_json::json!({ "hashes": hashes, "algorithm": "sha512" })).send().context("Modrinth недоступен")?;
        if !r.status().is_success() {
            bail!("Modrinth вернул ошибку {}", r.status().as_u16());
        }
        r.json().context("некорректный ответ Modrinth")
    }

    /// Обновления установленного: для каждого проекта с более новой версией — шаг плана установки.
    /// Выключенные проекты пропускаются, чтобы обновление не включило их обратно.
    pub fn updates(&self, installed: &[Installed], mc: &str, loader: &str, banned: &[String]) -> Result<Vec<Planned>> {
        let mut out = Vec::new();
        for i in installed.iter().filter(|i| !i.disabled) {
            let Some(v) = self.best_version(i.kind, &i.project_id, mc, loader)? else { continue };
            if !i.date.is_empty() && v.date_published <= i.date {
                continue;
            }
            // новая версия уже скачана (пусть и не выбрана) — это не обновление
            if installed.iter().any(|x| x.project_id == i.project_id && x.version == v.version_number) {
                continue;
            }
            let have: HashSet<String> = installed.iter().map(|x| x.project_id.clone()).filter(|id| id != &i.project_id).collect();
            for step in self.resolve(i.kind, &i.project_id, mc, loader, &have, banned)? {
                if !out.iter().any(|p: &Planned| p.project_id == step.project_id) {
                    out.push(Planned { replace: true, ..step });
                }
            }
        }
        Ok(out)
    }

    /// Строит план установки: выбранный проект и его обязательные зависимости, которых ещё нет.
    pub fn resolve(&self, kind: Kind, project: &str, mc: &str, loader: &str, installed: &HashSet<String>, banned: &[String]) -> Result<Vec<Planned>> {
        self.resolve_version(kind, project, None, mc, loader, installed, banned)
    }

    /// То же, но с выбранной игроком версией самого проекта.
    #[allow(clippy::too_many_arguments)]
    pub fn resolve_version(&self, kind: Kind, project: &str, version: Option<&str>, mc: &str, loader: &str, installed: &HashSet<String>, banned: &[String]) -> Result<Vec<Planned>> {
        let mut out = Vec::new();
        let mut seen = installed.clone();
        self.resolve_into(kind, project, version, mc, loader, &mut seen, banned, false, 0, &mut out)?;
        Ok(out)
    }

    #[allow(clippy::too_many_arguments)]
    fn resolve_into(&self, kind: Kind, project: &str, version: Option<&str>, mc: &str, loader: &str, seen: &mut HashSet<String>, banned: &[String], dependency: bool, depth: u8, out: &mut Vec<Planned>) -> Result<()> {
        if depth > 8 {
            bail!("слишком глубокая цепочка зависимостей");
        }
        if seen.contains(project) {
            return Ok(());
        }
        let info: Project = self.get(&format!("/project/{project}"), &[])?;
        if is_banned(banned, project, &info.slug) {
            bail!("«{}» запрещён правилами сборки", info.title);
        }
        let v = match version {
            Some(id) => self.versions(kind, project, mc, loader)?.into_iter().find(|v| v.id == id),
            None => self.best_version(kind, project, mc, loader)?,
        }
        .with_context(|| format!("для «{}» нет версии под Minecraft {mc}", info.title))?;
        seen.insert(project.to_string());
        seen.insert(v.project_id.clone());
        let file = v.files.iter().find(|f| f.primary).or_else(|| v.files.first()).context("у версии нет файлов")?;
        let name = safe_file_name(&file.filename)?;
        let path = match kind {
            Kind::Mod => format!("mods/user_{name}"),
            k => format!("{}/{name}", k.dir()),
        };
        for d in &v.dependencies {
            if d.dependency_type == "required" {
                if let Some(pid) = &d.project_id {
                    self.resolve_into(Kind::Mod, pid, None, mc, loader, seen, banned, true, depth + 1, out)?;
                }
            }
        }
        out.push(Planned {
            project_id: v.project_id.clone(),
            slug: info.slug,
            title: info.title,
            version_id: v.id.clone(),
            version: v.version_number.clone(),
            kind,
            path,
            url: file.url.clone(),
            size: file.size,
            sha512: file.hashes.sha512.to_lowercase(),
            dependency,
            date: v.date_published.clone(),
            replace: false,
        });
        Ok(())
    }

    /// Несколько проектов одним списком: общая зависимость попадает в него один раз, а выбранное самим игроком
    /// не помечается зависимостью, даже если другой выбранный мод его требует.
    #[allow(clippy::too_many_arguments)]
    pub fn resolve_many(&self, items: &[(Kind, String)], mc: &str, loader: &str, installed: &HashSet<String>, banned: &[String]) -> Result<Vec<Planned>> {
        let mut out = Vec::new();
        let mut seen = installed.clone();
        for (kind, project) in items {
            self.resolve_into(*kind, project, None, mc, loader, &mut seen, banned, false, 0, &mut out)?;
        }
        for step in out.iter_mut().filter(|p| items.iter().any(|(_, id)| *id == p.project_id)) {
            step.dependency = false;
        }
        Ok(out)
    }

    /// Названия проектов по идентификаторам.
    pub fn projects(&self, ids: &[String]) -> Result<Vec<Summary>> {
        self.get("/projects", &[("ids", serde_json::to_string(ids)?)])
    }

    /// Добавляет версию мода в список внешних файлов сборки (`.vrpg/external.json`): качает один раз, сверяет
    /// sha512 с Modrinth и записывает sha256. Прежняя версия того же проекта заменяется.
    pub fn pin_external(&self, pack: &Path, version_id: &str) -> Result<crate::sync::External> {
        use sha2::Sha256;
        let v: Version = self.get(&format!("/version/{version_id}"), &[])?;
        let f = v.files.iter().find(|f| f.primary).or_else(|| v.files.first()).context("у версии нет файлов")?;
        let name = safe_file_name(&f.filename)?;
        if !f.url.starts_with(crate::sync::EXTERNAL_PREFIX) {
            bail!("файл версии лежит не на Modrinth: {}", f.url);
        }
        let r = self.http.get(&f.url).send().context("не удалось скачать файл")?;
        if !r.status().is_success() {
            bail!("файл не скачан (код {})", r.status().as_u16());
        }
        let data = r.bytes()?;
        let hex = |b: &[u8]| b.iter().map(|x| format!("{x:02x}")).collect::<String>();
        if hex(&Sha512::digest(&data)) != f.hashes.sha512 {
            bail!("sha512 не совпала с указанной на Modrinth");
        }
        let entry = crate::sync::External { path: format!("mods/{name}"), url: f.url.clone(), sha256: hex(&Sha256::digest(&data)), size: data.len() as u64, project: v.project_id.clone() };
        let mut list = crate::sync::read_external(pack)?;
        list.retain(|e| e.project != entry.project && e.path != entry.path);
        list.push(entry.clone());
        list.sort_by(|a, b| a.path.cmp(&b.path));
        let file = pack.join(crate::sync::EXTERNAL_FILE);
        std::fs::create_dir_all(file.parent().unwrap())?;
        std::fs::write(file, serde_json::to_string_pretty(&list)? + "\n")?;
        Ok(entry)
    }

    /// Скачивает и ставит файлы плана. `progress(готово_байт, всего_байт, имя)`. Хэш проверяется до переименования.
    pub fn install(&self, root: &Path, plan: &[Planned], progress: &mut dyn FnMut(u64, u64, &str)) -> Result<()> {
        let total: u64 = plan.iter().map(|p| p.size).sum();
        let mut done = 0u64;
        for p in plan {
            progress(done, total, &p.title);
            let rel = crate::sync::safe_rel(&p.path)?;
            let full = root.join(&rel);
            std::fs::create_dir_all(full.parent().unwrap())?;
            let mut r = self.http.get(&p.url).send().context("не удалось скачать файл")?;
            if !r.status().is_success() {
                bail!("файл «{}» не скачан (код {})", p.title, r.status().as_u16());
            }
            let part = full.with_extension("part");
            let mut h = Sha512::new();
            {
                let mut f = std::fs::File::create(&part)?;
                let mut buf = vec![0u8; 64 * 1024];
                loop {
                    let n = std::io::Read::read(&mut r, &mut buf)?;
                    if n == 0 {
                        break;
                    }
                    h.update(&buf[..n]);
                    std::io::Write::write_all(&mut f, &buf[..n])?;
                }
            }
            let got: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
            if !p.sha512.is_empty() && got != p.sha512 {
                let _ = std::fs::remove_file(&part);
                bail!("контрольная сумма «{}» не совпала, файл не установлен", p.title);
            }
            if full.exists() {
                std::fs::remove_file(&full)?;
            }
            std::fs::rename(&part, &full)?;
            let _ = std::fs::remove_file(disabled_path(&full));
            // обновление: прежние файлы проекта убираем
            if p.replace {
                for old in list_installed(root).into_iter().filter(|i| i.project_id == p.project_id && i.path != p.path && !i.disabled) {
                    uninstall_file(root, &old.path)?;
                }
            }
            record(root, Installed { project_id: p.project_id.clone(), slug: p.slug.clone(), title: p.title.clone(), version: p.version.clone(), kind: p.kind, path: p.path.clone(), date: p.date.clone(), disabled: false })?;
            done += p.size;
        }
        progress(total, total, "");
        Ok(())
    }
}

/// Перекодирует картинку (PNG, WebP) в PNG.
pub fn to_png(bytes: &[u8]) -> Result<Vec<u8>> {
    let img = image::load_from_memory(bytes).context("неизвестный формат картинки")?;
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png)?;
    Ok(out.into_inner())
}

pub(crate) fn is_banned(banned: &[String], id: &str, slug: &str) -> bool {
    banned.iter().any(|b| b.eq_ignore_ascii_case(id) || b.eq_ignore_ascii_case(slug))
}

/// Имя файла из ответа внешнего сервиса: без путей и управляющих символов.
fn safe_file_name(n: &str) -> Result<String> {
    if n.is_empty() || n.contains(['/', '\\', ':']) || n.contains("..") || n.chars().any(|c| c.is_control()) {
        bail!("недопустимое имя файла: {n}");
    }
    Ok(n.to_string())
}

/// Проекты Modrinth, уже входящие в сборку: берутся из ссылок манифеста на их файлы.
pub fn pack_projects(root: &Path) -> HashSet<String> {
    crate::files::read_manifest(root)
        .map(|m| m.files.iter().filter_map(|f| f.url.strip_prefix("https://cdn.modrinth.com/data/")?.split('/').next().map(str::to_string)).collect())
        .unwrap_or_default()
}

pub fn list_installed(root: &Path) -> Vec<Installed> {
    let mut list: Vec<Installed> = std::fs::read_to_string(root.join(CONTENT_FILE)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    for i in &mut list {
        i.disabled = crate::sync::safe_rel(&i.path).map(|r| disabled_path(&root.join(r)).is_file()).unwrap_or(false);
    }
    list
}

pub(crate) fn disabled_path(p: &Path) -> std::path::PathBuf {
    let mut s = p.as_os_str().to_owned();
    s.push(".disabled");
    s.into()
}

/// Включает или выключает установленный проект, не удаляя файл (`имя.disabled` игра не загружает).
pub fn set_enabled(root: &Path, project_id: &str, enabled: bool) -> Result<()> {
    let item = list_installed(root).into_iter().find(|i| i.project_id == project_id).context("проект не установлен")?;
    let on = root.join(crate::sync::safe_rel(&item.path)?);
    let off = disabled_path(&on);
    let (from, to) = if enabled { (&off, &on) } else { (&on, &off) };
    if from.is_file() {
        std::fs::rename(from, to).context("не удалось переименовать файл")?;
    }
    Ok(())
}

fn save_list(root: &Path, list: &[Installed]) -> Result<()> {
    let p = root.join(CONTENT_FILE);
    std::fs::create_dir_all(p.parent().unwrap())?;
    std::fs::write(p, serde_json::to_string_pretty(list)?)?;
    Ok(())
}

pub(crate) fn record(root: &Path, item: Installed) -> Result<()> {
    let mut list = list_installed(root);
    list.retain(|i| i.path != item.path);
    list.push(item);
    save_list(root, &list)
}

/// Что написано о моде в `META-INF/neoforge.mods.toml`.
pub struct ModInfo {
    pub ids: Vec<String>,
    pub name: Option<String>,
    pub version: Option<String>,
}

/// Не jar или без описания — `None`.
pub fn mod_info(jar: &Path) -> Option<ModInfo> {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(jar).ok()?).ok()?;
    let mut text = String::new();
    std::io::Read::read_to_string(&mut zip.by_name("META-INF/neoforge.mods.toml").ok()?, &mut text).ok()?;
    let doc: toml_edit::DocumentMut = text.parse().ok()?;
    let mods = doc.get("mods")?.as_array_of_tables()?;
    let first = mods.iter().next()?;
    let field = |key: &str| first.get(key).and_then(|v| v.as_str()).map(str::to_string);
    Some(ModInfo {
        ids: mods.iter().filter_map(|t| t.get("modId")?.as_str().map(str::to_string)).collect(),
        name: field("displayName"),
        // `${file.jarVersion}` подставляется только игрой
        version: field("version").filter(|v| !v.contains("${")),
    })
}

fn mod_ids(jar: &Path) -> Vec<String> {
    mod_info(jar).map(|i| i.ids).unwrap_or_default()
}

/// Выключает (не удаляет) моды игрока, чей mod id уже есть в модах сборки: с двумя копиями игра не запустится.
pub fn disable_duplicates(root: &Path, m: &crate::sync::Manifest) -> Result<Vec<String>> {
    let Ok(dir) = std::fs::read_dir(root.join("mods")) else { return Ok(Vec::new()) };
    let user: Vec<std::path::PathBuf> = dir
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("user_") && n.ends_with(".jar")))
        .collect();
    if user.is_empty() {
        return Ok(Vec::new());
    }
    let mut pack = HashSet::new();
    for f in m.files.iter().filter(|f| f.path.starts_with("mods/") && f.path.ends_with(".jar")) {
        pack.extend(mod_ids(&root.join(crate::sync::safe_rel(&f.path)?)));
    }
    let mut off = Vec::new();
    for jar in user {
        if mod_ids(&jar).iter().any(|id| pack.contains(id)) {
            let to = disabled_path(&jar);
            let _ = std::fs::remove_file(&to);
            std::fs::rename(&jar, &to).context("не удалось выключить дубль мода")?;
            off.push(jar.file_name().unwrap().to_string_lossy().trim_start_matches("user_").to_string());
        }
    }
    off.sort();
    Ok(off)
}

/// Удаляет все скачанные версии проекта.
pub fn uninstall(root: &Path, project_id: &str) -> Result<()> {
    for i in list_installed(root).into_iter().filter(|i| i.project_id == project_id) {
        uninstall_file(root, &i.path)?;
    }
    Ok(())
}

/// Удаляет один установленный файл и запись о нём.
pub fn uninstall_file(root: &Path, path: &str) -> Result<()> {
    let mut list = list_installed(root);
    if !list.iter().any(|i| i.path == path) {
        return Ok(());
    }
    let full = root.join(crate::sync::safe_rel(path)?);
    for file in [disabled_path(&full), full] {
        match std::fs::remove_file(&file) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e).context("не удалось удалить файл"),
        }
    }
    list.retain(|i| i.path != path);
    save_list(root, &list)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    /// Фальшивый Modrinth: отвечает по подстроке строки запроса.
    fn server(routes: Vec<(&'static str, Vec<u8>)>, requests: usize) -> (String, std::thread::JoinHandle<()>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        let h = std::thread::spawn(move || {
            for _ in 0..requests {
                let (mut s, _) = l.accept().unwrap();
                let mut buf = [0u8; 8192];
                let n = s.read(&mut buf).unwrap();
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let line = req.lines().next().unwrap_or("").to_string();
                let body = routes.iter().find(|(k, _)| line.contains(k)).map(|(_, b)| b.clone());
                let (status, body) = match body {
                    Some(b) => (200, b),
                    None => (404, b"{}".to_vec()),
                };
                let head = format!("HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = s.write_all(head.as_bytes());
                let _ = s.write_all(&body);
            }
        });
        (url, h)
    }

    fn tmp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("vrpg-mr-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn sha(b: &[u8]) -> String {
        Sha512::digest(b).iter().map(|x| format!("{x:02x}")).collect()
    }

    #[test]
    fn description_loses_pictures_and_html() {
        let body = "# Title\n![shot](https://x.example/a.png) text<br>[![badge](https://b)](https://l)\n<img src=\"https://t\"><!-- a > b -->end a<b and 1 < 2 [link](https://ok)";
        let clean = plain_markdown(body);
        assert!(!clean.contains("x.example") && !clean.contains("<img") && !clean.contains("badge") && !clean.contains("https://t") && !clean.contains("a > b"), "{clean}");
        assert!(clean.contains("# Title") && clean.contains("1 < 2 [link](https://ok)") && clean.contains("end"), "{clean}");
    }

    #[test]
    fn search_filters_follow_the_build() {
        let on = Filter { compatible: true, client_only: true, categories: vec!["optimization".into()], ..Default::default() };
        assert_eq!(facets(Kind::Mod, "26.4.1", "neoforge", &on, &HashSet::new()), r#"[["project_type:mod"],["versions:26.4.1"],["categories:neoforge"],["server_side:unsupported","server_side:optional"],["categories:optimization"]]"#);
        // шейдерам и ресурспакам загрузчик сборки не подходит
        assert_eq!(facets(Kind::Shader, "26.4.1", "neoforge", &Filter { compatible: true, client_only: true, ..Default::default() }, &HashSet::new()), r#"[["project_type:shader"],["versions:26.4.1"]]"#);
        assert_eq!(facets(Kind::Mod, "26.4.1", "neoforge", &Filter::default(), &HashSet::new()), r#"[["project_type:mod"]]"#);
    }

    #[test]
    fn installed_projects_are_excluded_by_the_search_itself() {
        let have: HashSet<String> = ["B".to_string(), "A".to_string()].into();
        let f = Filter { hide_installed: true, ..Default::default() };
        assert_eq!(facets(Kind::Mod, "26.4.1", "neoforge", &f, &have), r#"[["project_type:mod"],["project_id!=A"],["project_id!=B"]]"#);
    }

    #[test]
    fn search_marks_compatibility_and_bans() {
        let body = br#"{"hits":[
          {"project_id":"A","slug":"good","title":"Good","versions":["26.4.1","26.3"],"categories":["neoforge","fabric"]},
          {"project_id":"B","slug":"old","title":"Old","versions":["1.20"],"categories":["neoforge"]},
          {"project_id":"C","slug":"fabriconly","title":"F","versions":["26.4.1"],"categories":["fabric"]},
          {"project_id":"D","slug":"xray","title":"X","versions":["26.4.1"],"categories":["neoforge"]}]}"#;
        let (url, h) = server(vec![("/search", body.to_vec())], 1);
        let m = Modrinth::with_base(&url).unwrap();
        let hits = m.search(Kind::Mod, "", "26.4.1", "neoforge", &["xray".to_string()], 0, &Filter::default(), &HashSet::new()).unwrap().hits;
        let flags: Vec<_> = hits.iter().map(|h| (h.compatible, h.banned)).collect();
        assert_eq!(flags, vec![(true, false), (false, false), (false, false), (false, true)]);
        h.join().unwrap();
    }

    #[test]
    fn resolve_adds_required_dependencies_once() {
        let main_v = br#"[{"id":"v1","project_id":"MAIN","version_number":"1.0","version_type":"release",
          "files":[{"url":"U","filename":"main.jar","primary":true,"size":3,"hashes":{"sha512":"x"}}],
          "dependencies":[{"project_id":"LIB","dependency_type":"required"},{"project_id":"OPT","dependency_type":"optional"}]}]"#;
        let lib_v = br#"[{"id":"v2","project_id":"LIB","version_number":"2.0","version_type":"release",
          "files":[{"url":"U2","filename":"lib.jar","primary":true,"size":4,"hashes":{"sha512":"y"}}],"dependencies":[]}]"#;
        let (url, h) = server(
            vec![
                ("/project/MAIN/version", main_v.to_vec()),
                ("/project/LIB/version", lib_v.to_vec()),
                ("/project/MAIN ", br#"{"title":"Main","slug":"main"}"#.to_vec()),
                ("/project/LIB ", br#"{"title":"Lib","slug":"lib"}"#.to_vec()),
            ],
            4,
        );
        let m = Modrinth::with_base(&url).unwrap();
        let plan = m.resolve(Kind::Mod, "MAIN", "26.4.1", "neoforge", &HashSet::new(), &[]).unwrap();
        let names: Vec<_> = plan.iter().map(|p| (p.slug.as_str(), p.dependency, p.path.as_str())).collect();
        assert_eq!(names, vec![("lib", true, "mods/user_lib.jar"), ("main", false, "mods/user_main.jar")]);
        h.join().unwrap();
    }

    #[test]
    fn several_picks_share_dependencies() {
        let version = |id: &str, deps: &str| format!(r#"[{{"id":"v{id}","project_id":"{id}","version_number":"1","version_type":"release",
          "files":[{{"url":"U","filename":"{id}.jar","primary":true,"size":1,"hashes":{{"sha512":"x"}}}}],"dependencies":[{deps}]}}]"#).into_bytes();
        let info = |id: &str| format!(r#"{{"title":"{id}","slug":"{id}"}}"#).into_bytes();
        let needs = r#"{"project_id":"LIB","dependency_type":"required"}"#;
        let (url, h) = server(
            vec![
                ("/project/A/version", version("A", needs)),
                ("/project/B/version", version("B", needs)),
                ("/project/LIB/version", version("LIB", "")),
                ("/project/A ", info("A")),
                ("/project/B ", info("B")),
                ("/project/LIB ", info("LIB")),
            ],
            6,
        );
        let m = Modrinth::with_base(&url).unwrap();
        let pick = |ids: &[&str]| ids.iter().map(|i| (Kind::Mod, i.to_string())).collect::<Vec<_>>();
        // LIB выбран сам и нужен обоим: в списке один раз и не как зависимость
        let plan = m.resolve_many(&pick(&["A", "B", "LIB"]), "26.4.1", "neoforge", &HashSet::new(), &[]).unwrap();
        let rows: Vec<_> = plan.iter().map(|p| (p.project_id.as_str(), p.dependency)).collect();
        assert_eq!(rows, vec![("LIB", false), ("A", false), ("B", false)]);
        h.join().unwrap();
    }

    #[test]
    fn banned_project_is_refused() {
        let (url, h) = server(vec![("/project/X ", br#"{"title":"X-Ray","slug":"xray"}"#.to_vec())], 1);
        let m = Modrinth::with_base(&url).unwrap();
        let e = m.resolve(Kind::Mod, "X", "26.4.1", "neoforge", &HashSet::new(), &["xray".to_string()]).unwrap_err();
        assert!(e.to_string().contains("запрещён"));
        h.join().unwrap();
    }

    #[test]
    fn install_verifies_hash_and_records() {
        let root = tmp("install");
        let data = b"jar-bytes".to_vec();
        let (url, h) = server(vec![("/f/ok.jar", data.clone()), ("/f/bad.jar", b"other".to_vec())], 2);
        let m = Modrinth::with_base(&url).unwrap();
        let mk = |file: &str, hash: String| Planned {
            project_id: "P".into(), slug: "p".into(), title: "P".into(), version_id: "v".into(), version: "1".into(),
            kind: Kind::Mod, path: "mods/user_p.jar".into(), url: format!("{url}/f/{file}"), size: 9, sha512: hash, dependency: false, date: String::new(), replace: false,
        };
        // неверный хэш: файл не появляется
        assert!(m.install(&root, &[mk("bad.jar", sha(&data))], &mut |_, _, _| {}).is_err());
        assert!(!root.join("mods/user_p.jar").exists());
        assert!(list_installed(&root).is_empty());
        // верный хэш: файл и запись
        m.install(&root, &[mk("ok.jar", sha(&data))], &mut |_, _, _| {}).unwrap();
        assert_eq!(std::fs::read(root.join("mods/user_p.jar")).unwrap(), data);
        assert_eq!(list_installed(&root).len(), 1);
        uninstall(&root, "P").unwrap();
        assert!(!root.join("mods/user_p.jar").exists() && list_installed(&root).is_empty());
        h.join().unwrap();
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn an_update_keeps_parked_versions() {
        let root = tmp("parked");
        std::fs::create_dir_all(root.join("mods")).unwrap();
        std::fs::write(root.join("mods/user_old.jar"), b"1").unwrap();
        std::fs::write(root.join("mods/user_parked.jar.disabled"), b"0").unwrap();
        for path in ["mods/user_old.jar", "mods/user_parked.jar"] {
            record(&root, Installed { project_id: "P".into(), slug: "p".into(), title: "P".into(), version: path.into(), kind: Kind::Mod, path: path.into(), date: String::new(), disabled: false }).unwrap();
        }
        let data = b"new".to_vec();
        let (url, h) = server(vec![("/f/new.jar", data.clone())], 1);
        let step = Planned {
            project_id: "P".into(), slug: "p".into(), title: "P".into(), version_id: "v".into(), version: "2".into(),
            kind: Kind::Mod, path: "mods/user_new.jar".into(), url: format!("{url}/f/new.jar"), size: 3, sha512: sha(&data), dependency: false, date: String::new(), replace: true,
        };
        Modrinth::with_base(&url).unwrap().install(&root, &[step], &mut |_, _, _| {}).unwrap();
        assert!(!root.join("mods/user_old.jar").exists() && root.join("mods/user_parked.jar.disabled").is_file());
        assert_eq!(list_installed(&root).len(), 2);
        h.join().unwrap();
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn webp_is_converted_to_png() {
        let img = image::RgbaImage::from_pixel(4, 4, image::Rgba([10, 200, 30, 255]));
        let mut webp = std::io::Cursor::new(Vec::new());
        image::codecs::webp::WebPEncoder::new_lossless(&mut webp).encode(img.as_raw(), 4, 4, image::ExtendedColorType::Rgba8).unwrap();
        let png = to_png(&webp.into_inner()).unwrap();
        assert_eq!(&png[1..4], b"PNG");
        assert!(to_png(b"not an image").is_err());
    }

    #[test]
    fn hostile_file_names_rejected() {
        for n in ["../x.jar", "a/b.jar", "c:x.jar", ""] {
            assert!(safe_file_name(n).is_err(), "{n}");
        }
        assert!(safe_file_name("ok-1.0.jar").is_ok());
    }

    fn jar(path: &std::path::Path, id: &str) {
        let mut z = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        z.start_file("META-INF/neoforge.mods.toml", zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(format!("modLoader=\"javafml\"\n[[mods]]\nmodId=\"{id}\"\n").as_bytes()).unwrap();
        z.finish().unwrap();
    }

    #[test]
    fn player_copy_of_a_pack_mod_is_disabled_not_deleted() {
        let root = tmp("dups");
        std::fs::create_dir_all(root.join("mods")).unwrap();
        jar(&root.join("mods/sodium.jar"), "sodium");
        jar(&root.join("mods/user_my-sodium.jar"), "sodium");
        jar(&root.join("mods/user_map.jar"), "map");
        let entry = crate::sync::FileEntry { path: "mods/sodium.jar".into(), sha256: String::new(), size: 0, url: String::new() };
        let m = crate::sync::Manifest { version: 1, build: "b".into(), revision: "r".into(), managed: vec![], files: vec![entry] };
        assert_eq!(disable_duplicates(&root, &m).unwrap(), vec!["my-sodium.jar"]);
        assert!(root.join("mods/user_my-sodium.jar.disabled").is_file() && root.join("mods/user_map.jar").is_file());
        assert!(disable_duplicates(&root, &m).unwrap().is_empty());
    }

    #[test]
    fn user_areas_are_added_once() {
        let r = with_user_areas(with_user_areas(Rules::default()));
        assert_eq!(r.editable.iter().filter(|e| *e == "mods/user_*.jar").count(), 1);
    }
}
