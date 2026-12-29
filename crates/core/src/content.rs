//! Вкладка «Контент»: всё, что лежит в `mods`, `resourcepacks` и `shaderpacks`, — и из сборки, и своё, — и
//! выключение того, что выключать можно. Выключенный файл переименовывается в `<имя>.disabled`: игра его не берёт.
//!
//! Выбор игрока по файлам сборки запоминается в `.vrpg/off.json`: при обновлении мода файл получает новое имя,
//! и без этой записи новая версия включилась бы сама.

use crate::api::Rules;
use crate::files::read_manifest;
use crate::ids;
use crate::modrinth::{Installed, Kind, Modrinth, disabled_path, is_banned, list_installed, mod_info, record};
use crate::sync::{self, Manifest};
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::Path;

/// Все пути, что когда-либо приходили со сборкой: оставшийся от прежней версии файл — не «положенный игроком».
const HISTORY_FILE: &str = ".vrpg/pack-history.json";
/// Файлы сборки меняет кто-то один: запуск (до выхода из игры), установка или подхват. Иначе подхват принял бы
/// за «положенное игроком» ещё не записанные в манифест файлы обновления.
pub static WORK: std::sync::Mutex<()> = std::sync::Mutex::new(());

const OFF_FILE: &str = ".vrpg/off.json";
/// Какая из нескольких версий выбрана (чтобы выключение и включение её не меняли).
const CHOSEN_FILE: &str = ".vrpg/chosen.json";
const KINDS: [(&str, &str); 3] = [("mods/", "mod"), ("resourcepacks/", "resourcepack"), ("shaderpacks/", "shader")];

#[derive(Debug, Serialize, PartialEq)]
pub struct Item {
    /// Путь без `.disabled`.
    pub path: String,
    pub title: String,
    pub version: String,
    /// `mod`, `resourcepack` или `shader`.
    pub kind: &'static str,
    /// Файл из сборки; иначе добавлен игроком.
    pub pack: bool,
    /// Сборка не разрешает его менять.
    pub locked: bool,
    pub enabled: bool,
    /// Идентификатор проекта на Modrinth, если файл узнан.
    pub project_id: String,
    /// Не из сборки: можно удалить.
    pub removable: bool,
    /// Свой мод, которого нет на Modrinth.
    pub unknown: bool,
    /// Все скачанные версии, новые сверху; пусто, если версия одна.
    pub versions: Vec<Choice>,
    #[serde(skip)]
    date: String,
    #[serde(skip)]
    mod_id: String,
}

#[derive(Debug, Serialize, PartialEq, Clone)]
pub struct Choice {
    pub path: String,
    pub version: String,
    pub date: String,
    pub enabled: bool,
}

/// Выключенный игроком файл сборки: путь и mod id внутри него.
#[derive(Debug, Serialize, Deserialize, Default)]
struct Off(BTreeMap<String, Vec<String>>);

fn read_off(root: &Path) -> Off {
    std::fs::read_to_string(root.join(OFF_FILE)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn write_off(root: &Path, off: &Off) -> Result<()> {
    let p = root.join(OFF_FILE);
    std::fs::create_dir_all(p.parent().unwrap())?;
    std::fs::write(p, serde_json::to_string_pretty(off)?)?;
    Ok(())
}

pub(crate) fn kind_of(path: &str) -> Option<&'static str> {
    let (dir, kind) = KINDS.iter().find(|(dir, _)| path.starts_with(dir))?;
    let name = &path[dir.len()..];
    // только сами паки: настройки шейдеров и распакованные каталоги сюда не попадают
    let lower = name.to_ascii_lowercase();
    let fits = if *kind == "mod" { lower.ends_with(".jar") } else { lower.ends_with(".zip") };
    (!name.contains('/') && fits).then_some(*kind)
}

/// Всё содержимое трёх каталогов, по одной строке на файл.
fn files(root: &Path, rules: &Rules) -> Vec<Item> {
    let pack: HashSet<String> = read_manifest(root).map(|m| m.files.into_iter().map(|f| f.path.replace('\\', "/")).collect()).unwrap_or_default();
    let installed = list_installed(root);
    let known = ids::known(root);
    let unknown = unknown_mods(root);
    let mut paths: HashSet<String> = pack.iter().filter(|p| kind_of(p).is_some()).cloned().collect();
    for (dir, _) in KINDS {
        let mut found = Vec::new();
        sync::walk(&root.join(dir.trim_end_matches('/')), root, &mut found);
        for p in found {
            let p = p.strip_suffix(".disabled").unwrap_or(&p).to_string();
            if kind_of(&p).is_some() && (pack.contains(&p) || sync::is_editable(rules, &p)) {
                paths.insert(p);
            }
        }
    }
    let mut items: Vec<Item> = paths
        .into_iter()
        .filter_map(|path| {
            let kind = kind_of(&path)?;
            let full = root.join(sync::safe_rel(&path).ok()?);
            let off = disabled_path(&full);
            let enabled = full.is_file();
            if !enabled && !off.is_file() {
                return None;
            }
            let from_pack = pack.contains(&path);
            let record = installed.iter().find(|i| i.path == path);
            let file = path.rsplit('/').next().unwrap_or(&path);
            let (mut title, mut version) = (file.trim_start_matches("user_").trim_end_matches(".jar").trim_end_matches(".zip").to_string(), String::new());
            let info = (kind == "mod").then(|| mod_info(if enabled { &full } else { &off })).flatten();
            let found = known.get(&path);
            let mod_id = info.as_ref().and_then(|i| i.ids.first().cloned()).unwrap_or_default();
            if let Some(i) = record {
                (title, version) = (i.title.clone(), i.version.clone());
            } else if let Some(info) = info {
                (title, version) = (info.name.unwrap_or(title), info.version.unwrap_or_default());
            }
            if version.is_empty() {
                version = found.map(|k| k.version.clone()).unwrap_or_default();
            }
            let date = record.map(|i| i.date.clone()).filter(|d| !d.is_empty()).or_else(|| found.map(|k| k.date.clone())).unwrap_or_default();
            Some(Item {
                locked: from_pack && !sync::keeps_edits(rules, &path),
                pack: from_pack,
                project_id: record.map(|i| i.project_id.clone()).or_else(|| found.map(|k| k.project_id.clone())).unwrap_or_default(),
                removable: !from_pack,
                unknown: !from_pack && unknown.contains(&path),
                versions: Vec::new(),
                date,
                mod_id,
                path,
                title,
                version,
                kind,
                enabled,
            })
        })
        .collect();
    items.sort_by_cached_key(|i| (i.pack, i.locked, i.title.to_lowercase(), i.path.clone()));
    items
}

fn read_chosen(root: &Path) -> HashSet<String> {
    std::fs::read_to_string(root.join(CHOSEN_FILE)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

/// Что считается одним и тем же: у мода — mod id (игра не загрузит две копии), у паков — проект.
fn group_of(i: &Item) -> String {
    let id = if i.mod_id.is_empty() { &i.project_id } else { &i.mod_id };
    if id.is_empty() { i.path.clone() } else { format!("{}:{id}", i.kind) }
}

/// Строки вкладки: несколько скачанных версий одного мода — одна строка со списком версий.
pub fn list(root: &Path, rules: &Rules) -> Vec<Item> {
    let all = files(root, rules);
    let locked: HashSet<String> = all.iter().filter(|i| i.locked).map(group_of).collect();
    let chosen = read_chosen(root);
    let mut groups: BTreeMap<String, Vec<Item>> = BTreeMap::new();
    for item in all {
        let mut key = group_of(&item);
        // закреплённый сборкой мод не объединяется с копиями игрока; два файла самой сборки — тоже
        if locked.contains(&key) || (item.pack && groups.get(&key).is_some_and(|g| g.iter().any(|x| x.pack))) {
            key = item.path.clone();
        }
        groups.entry(key).or_default().push(item);
    }
    let mut rows: Vec<Item> = groups
        .into_values()
        .map(|mut group| {
            group.sort_by(|a, b| (&b.date, &b.version, &b.path).cmp(&(&a.date, &a.version, &a.path)));
            let at = group.iter().position(|i| i.enabled).or_else(|| group.iter().position(|i| chosen.contains(&i.path))).unwrap_or(0);
            let pack = group.iter().any(|i| i.pack);
            let project_id = group.iter().map(|i| i.project_id.clone()).find(|p| !p.is_empty()).unwrap_or_default();
            let versions: Vec<Choice> = if group.len() > 1 { group.iter().map(|i| Choice { path: i.path.clone(), version: i.version.clone(), date: i.date.clone(), enabled: i.enabled }).collect() } else { Vec::new() };
            let mut row = group.swap_remove(at);
            row.pack = pack;
            if row.project_id.is_empty() {
                row.project_id = project_id;
            }
            row.versions = versions;
            row
        })
        .collect();
    rows.sort_by_cached_key(|i| (i.pack, i.locked, i.title.to_lowercase(), i.path.clone()));
    rows
}

/// Включает файл (остальные версии того же мода выключаются) или выключает мод целиком.
pub fn set_enabled(root: &Path, rules: &Rules, path: &str, enabled: bool) -> Result<()> {
    let rows = list(root, rules);
    let row = rows.iter().find(|r| r.path == path || r.versions.iter().any(|v| v.path == path));
    let paths: Vec<String> = match row {
        Some(r) if !r.versions.is_empty() => r.versions.iter().map(|v| v.path.clone()).collect(),
        _ => vec![path.to_string()],
    };
    // копию мода, который сборка закрепила, включить нельзя: с двумя копиями игра не запустится
    if let Some(r) = row.filter(|r| enabled && !r.pack && !r.mod_id.is_empty()) {
        if rows.iter().any(|other| other.locked && other.mod_id == r.mod_id) {
            bail!("этот мод закреплён сборкой");
        }
    }
    for other in paths.iter().filter(|p| !enabled || *p != path) {
        rename_one(root, rules, other, false)?;
    }
    if enabled {
        rename_one(root, rules, path, true)?;
    }
    if paths.len() > 1 {
        let mut chosen = read_chosen(root);
        // при выключении остаётся прежний выбор
        let pick = if enabled { Some(path.to_string()) } else { row.map(|r| r.path.clone()) };
        chosen.retain(|p| !paths.contains(p));
        chosen.extend(pick);
        let file = root.join(CHOSEN_FILE);
        std::fs::create_dir_all(file.parent().unwrap())?;
        std::fs::write(file, serde_json::to_string(&chosen)?)?;
    }
    Ok(())
}

/// Проекты, которые сборка закрепила: докачивать и менять их версии нельзя.
pub fn locked_projects(root: &Path, rules: &Rules) -> HashSet<String> {
    list(root, rules).into_iter().filter(|i| i.locked && !i.project_id.is_empty()).map(|i| i.project_id).collect()
}

/// Переименовывает один файл. Файл сборки под замком выключить нельзя.
fn rename_one(root: &Path, rules: &Rules, path: &str, enabled: bool) -> Result<()> {
    if kind_of(path).is_none() {
        bail!("этот файл выключить нельзя");
    }
    let full = root.join(sync::safe_rel(path)?);
    let off_path = disabled_path(&full);
    let from_pack = read_manifest(root).is_some_and(|m| m.files.iter().any(|f| f.path == path));
    if enabled && !from_pack && !kind_of(path).is_some_and(|k| rules.allows_own(k)) {
        bail!("в этой сборке свой контент этого типа запрещён");
    }
    if enabled && !from_pack && banned_files(root, rules).contains(path) {
        bail!("этот файл запрещён сборкой");
    }
    let allowed = if from_pack { sync::keeps_edits(rules, path) } else { sync::is_editable(rules, path) };
    if !allowed {
        bail!("сборка не разрешает менять этот файл");
    }
    let (from, to) = if enabled { (&off_path, &full) } else { (&full, &off_path) };
    if from.is_file() {
        if to.is_file() {
            std::fs::remove_file(to).context("не удалось заменить файл")?;
        }
        std::fs::rename(from, to).context("не удалось переименовать файл")?;
    }
    if from_pack {
        let mut off = read_off(root);
        if enabled {
            let ids = off.0.remove(path).unwrap_or_default();
            off.0.retain(|_, other| !other.iter().any(|id| ids.contains(id)));
        } else {
            off.0.insert(path.to_string(), mod_info(&off_path).map(|i| i.ids).unwrap_or_default());
        }
        write_off(root, &off)?;
    }
    Ok(())
}

/// После обновления: снова выключает то, что игрок выключил, в том числе новую версию того же мода.
pub fn apply_off(root: &Path, m: &Manifest, rules: &Rules) -> Result<()> {
    let mut off = read_off(root);
    if off.0.is_empty() {
        return Ok(());
    }
    let ids: HashSet<String> = off.0.values().flatten().cloned().collect();
    for f in &m.files {
        if kind_of(&f.path).is_none() || !sync::keeps_edits(rules, &f.path) {
            continue;
        }
        let full = root.join(sync::safe_rel(&f.path)?);
        if !full.is_file() {
            continue;
        }
        let own_ids = mod_info(&full).map(|i| i.ids).unwrap_or_default();
        if off.0.contains_key(&f.path) || own_ids.iter().any(|id| ids.contains(id)) {
            let to = disabled_path(&full);
            let _ = std::fs::remove_file(&to);
            std::fs::rename(&full, &to).context("не удалось выключить мод")?;
            off.0.insert(f.path.clone(), own_ids);
        }
    }
    // выключенные копии файлов, которых в сборке больше нет, и записи о них не нужны
    let now: HashSet<&str> = m.files.iter().map(|f| f.path.as_str()).collect();
    for path in off.0.keys().filter(|p| !now.contains(p.as_str())) {
        if let Ok(rel) = sync::safe_rel(path) {
            let _ = std::fs::remove_file(disabled_path(&root.join(rel)));
        }
    }
    off.0.retain(|path, _| now.contains(path.as_str()));
    write_off(root, &off)
}

/// Свои моды, происхождение которых неизвестно: не из сборки, не из лаунчера и не узнаны на Modrinth.
fn unknown_mods(root: &Path) -> HashSet<String> {
    let known = ids::known(root);
    let mut ours = read_history(root);
    ours.extend(read_manifest(root).into_iter().flat_map(|m| m.files).map(|f| f.path));
    ours.extend(list_installed(root).into_iter().map(|i| i.path));
    foreign(root, &ours).into_iter().filter(|p| p.starts_with("mods/") && !known.contains_key(p)).collect()
}

/// Удаляет свой файл игрока. Файл из сборки так удалить нельзя.
pub fn remove(root: &Path, path: &str) -> Result<()> {
    if list_installed(root).iter().any(|i| i.path == path) {
        return crate::modrinth::uninstall_file(root, path);
    }
    if kind_of(path).is_none() || read_manifest(root).is_some_and(|m| m.files.iter().any(|f| f.path == path)) {
        bail!("этот файл удалить нельзя");
    }
    delete_both(&root.join(sync::safe_rel(path)?))
}

/// Удаляет файл и его выключенную копию.
fn delete_both(full: &Path) -> Result<()> {
    for file in [disabled_path(full), full.to_path_buf()] {
        if file.is_file() {
            std::fs::remove_file(file).context("не удалось удалить файл")?;
        }
    }
    Ok(())
}

/// Удаляет моды, которые сборка убрала. Очистка по правилам этого не делает, когда игроку разрешено менять всю
/// папку модов, и убранный мод продолжал бы грузиться. Удалённый путь забывается: положенный снова вручную файл
/// считается уже файлом игрока.
pub fn drop_removed(root: &Path, m: &Manifest) -> Result<usize> {
    let mut history = read_history(root);
    let mut keep: HashSet<String> = m.files.iter().map(|f| f.path.clone()).collect();
    keep.extend(list_installed(root).into_iter().map(|i| i.path));
    let gone: Vec<String> = history.iter().filter(|p| p.starts_with("mods/") && !p.starts_with("mods/user_") && !keep.contains(*p)).cloned().collect();
    let mut removed = 0;
    // mod id тех, что были включены: их новая версия не должна остаться выключенной
    let mut active = HashSet::new();
    for path in &gone {
        let full = root.join(sync::safe_rel(path)?);
        removed += usize::from(full.is_file() || disabled_path(&full).is_file());
        if let Some(info) = full.is_file().then(|| mod_info(&full)).flatten() {
            active.extend(info.ids);
        }
        delete_both(&full)?;
        history.remove(path);
    }
    let mut off = read_off(root);
    let back: Vec<String> = off.0.iter().filter(|(path, ids)| !gone.contains(path) && ids.iter().any(|id| active.contains(id))).map(|(path, _)| path.clone()).collect();
    for path in &back {
        let full = root.join(sync::safe_rel(path)?);
        if disabled_path(&full).is_file() && !full.is_file() {
            std::fs::rename(disabled_path(&full), &full).context("не удалось включить мод")?;
        }
        off.0.remove(path);
    }
    if !back.is_empty() {
        write_off(root, &off)?;
    }
    if !gone.is_empty() {
        std::fs::write(root.join(HISTORY_FILE), serde_json::to_string(&history)?)?;
    }
    Ok(removed)
}

/// Пути файлов, чей проект, версия или mod id запрещены сборкой.
fn banned_files(root: &Path, rules: &Rules) -> HashSet<String> {
    let strangers = if rules.allow_unknown_mods { HashSet::new() } else { unknown_mods(root) };
    if rules.banned_mods.is_empty() && rules.banned_versions.is_empty() {
        return strangers;
    }
    let mut out: HashSet<String> = ids::known(root).into_iter().filter(|(_, k)| rules.bans(&k.project_id) || rules.bans_version(&k.version_id)).map(|(p, _)| p).collect();
    out.extend(list_installed(root).into_iter().filter(|i| rules.bans(&i.project_id) || rules.bans(&i.slug)).map(|i| i.path));
    let mut mods = Vec::new();
    sync::walk(&root.join("mods"), root, &mut mods);
    for p in mods.into_iter().filter(|p| p.ends_with(".jar")) {
        if sync::safe_rel(&p).ok().and_then(|r| mod_info(&root.join(r))).is_some_and(|i| i.ids.iter().any(|id| rules.bans(id))) {
            out.insert(p);
        }
    }
    out.extend(strangers);
    out
}

/// Выключает (не удаляет) своё там, где сборка это запретила. Паки-папки игра читает под любым именем,
/// поэтому они переносятся в `.vrpg/parked` и возвращаются, когда запрет снят.
pub fn disable_forbidden(root: &Path, m: &Manifest, rules: &Rules) -> Result<Vec<String>> {
    let banned = banned_files(root, rules);
    let pack: HashSet<&str> = m.files.iter().map(|f| f.path.as_str()).collect();
    let pack_folders: HashSet<String> = m.files.iter().filter_map(|f| Some(f.path.splitn(3, '/').collect::<Vec<_>>()).filter(|p| p.len() == 3).map(|p| format!("{}/{}", p[0], p[1]))).collect();
    let mut off = Vec::new();
    for (dir, kind) in KINDS {
        let dir = dir.trim_end_matches('/');
        let parked = root.join(".vrpg").join("parked").join(dir);
        if rules.allows_own(kind) {
            for path in banned.iter().filter(|p| kind_of(p) == Some(kind) && !pack.contains(p.as_str())) {
                let full = root.join(sync::safe_rel(path)?);
                if full.is_file() {
                    let to = disabled_path(&full);
                    let _ = std::fs::remove_file(&to);
                    std::fs::rename(&full, to).context("не удалось выключить запрещённый файл")?;
                    off.push(path.rsplit('/').next().unwrap_or(path).to_string());
                }
            }
            for e in std::fs::read_dir(&parked).into_iter().flatten().flatten() {
                let back = root.join(dir).join(e.file_name());
                if !back.exists() {
                    std::fs::create_dir_all(root.join(dir))?;
                    std::fs::rename(e.path(), back).context("не удалось вернуть папку")?;
                }
            }
            continue;
        }
        for e in std::fs::read_dir(root.join(dir)).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let path = format!("{dir}/{name}");
            if e.path().is_dir() {
                if kind != "mod" && !pack_folders.contains(&path) {
                    std::fs::create_dir_all(&parked)?;
                    let to = parked.join(&name);
                    if to.exists() {
                        std::fs::remove_dir_all(&to).context("не удалось заменить папку")?;
                    }
                    std::fs::rename(e.path(), to).context("не удалось убрать папку")?;
                    off.push(name);
                }
            } else if kind_of(&path).is_some() && !pack.contains(path.as_str()) {
                let to = disabled_path(&e.path());
                let _ = std::fs::remove_file(&to);
                std::fs::rename(e.path(), to).context("не удалось выключить свой файл")?;
                off.push(name);
            }
        }
    }
    off.sort();
    Ok(off)
}

fn read_history(root: &Path) -> HashSet<String> {
    std::fs::read_to_string(root.join(HISTORY_FILE)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

pub fn remember_pack(root: &Path, m: &Manifest) -> Result<()> {
    let mut all = read_history(root);
    all.extend(m.files.iter().map(|f| f.path.clone()).filter(|p| kind_of(p).is_some()));
    let file = root.join(HISTORY_FILE);
    std::fs::create_dir_all(file.parent().unwrap())?;
    std::fs::write(file, serde_json::to_string(&all)?)?;
    Ok(())
}

/// Что появилось от сборки и от самого лаунчера.
fn ours(root: &Path, manifest: Manifest) -> HashSet<String> {
    let mut ours = read_history(root);
    ours.extend(manifest.files.into_iter().map(|f| f.path));
    ours.extend(list_installed(root).into_iter().map(|i| i.path));
    ours
}

/// Положенное игроком вручную (пути без `.disabled`).
fn foreign(root: &Path, ours: &HashSet<String>) -> Vec<String> {
    let mut out = Vec::new();
    for (dir, _) in KINDS {
        let mut found = Vec::new();
        sync::walk(&root.join(dir.trim_end_matches('/')), root, &mut found);
        out.extend(found.into_iter().map(|p| p.strip_suffix(".disabled").unwrap_or(&p).to_string()).filter(|p| kind_of(p).is_some() && !ours.contains(p)));
    }
    out
}

/// Когда Modrinth не ответил: положенные моды выключаются под именем `user_…`, чтобы очистка их не удалила.
/// Узнаются и включаются при следующем удачном подхвате или переключателем.
pub fn park_unchecked(root: &Path) -> Result<Vec<String>> {
    let Some(manifest) = read_manifest(root) else { return Ok(Vec::new()) };
    let mut parked = Vec::new();
    for path in foreign(root, &ours(root, manifest)) {
        let Some(name) = path.strip_prefix("mods/").filter(|n| !n.starts_with("user_")) else { continue };
        let full = root.join(sync::safe_rel(&path)?);
        let to = disabled_path(&root.join(sync::safe_rel(&format!("mods/user_{name}"))?));
        if full.is_file() && !to.exists() {
            std::fs::rename(full, to).context("не удалось отложить мод")?;
            parked.push(name.to_string());
        }
    }
    Ok(parked)
}

/// Положенное вручную и неизвестное Modrinth: получает имя `user_…`, чтобы очистка его не удалила. Выключается,
/// если сборка такие моды не принимает.
fn take_unknown(root: &Path, rules: &Rules) -> Result<Vec<String>> {
    let allowed = rules.allows_own("mod") && rules.allow_unknown_mods;
    let mut taken = Vec::new();
    for path in unknown_mods(root) {
        let Some(name) = path.strip_prefix("mods/").filter(|n| !n.starts_with("user_")) else { continue };
        let full = root.join(sync::safe_rel(&path)?);
        let from = if full.is_file() { full.clone() } else { disabled_path(&full) };
        let target = root.join(sync::safe_rel(&format!("mods/user_{name}"))?);
        let to = if allowed && full.is_file() { target.clone() } else { disabled_path(&target) };
        if !target.exists() && !disabled_path(&target).exists() {
            std::fs::rename(from, to).context("не удалось взять мод на учёт")?;
            taken.push(name.to_string());
        }
    }
    taken.sort();
    Ok(taken)
}

/// Берёт на учёт то, что игрок сам положил в папки и что есть на Modrinth: название, версия, удаление и
/// обновления — как у поставленного из лаунчера. Мод получает имя `user_…`, иначе запуск счёл бы его лишним;
/// не подходящий сборке кладётся выключенным. Неизвестное Modrinth не трогается.
pub fn adopt(root: &Path, m: &Modrinth, rules: &Rules, mc: &str, loader: &str, banned: &[String]) -> Result<Vec<String>> {
    // до первой установки сборки не отличить своё от её файлов
    let Some(manifest) = read_manifest(root) else { return Ok(Vec::new()) };
    let ours = ours(root, manifest);
    // без положенного вручную в сеть не ходим: обычный запуск не должен ждать Modrinth
    if foreign(root, &ours).is_empty() {
        return Ok(Vec::new());
    }
    ids::identify(root, m)?;
    let found: Vec<(String, ids::Known)> = ids::known(root)
        .into_iter()
        .filter(|(path, _)| !ours.contains(path) && kind_of(path).is_some())
        .collect();
    let strangers = take_unknown(root, rules)?;
    if found.is_empty() {
        return Ok(strangers);
    }
    // подходит ли версия сборке, известно только из ответа по файлу
    let mut hashes = Vec::new();
    let mut files = Vec::new();
    for (path, known) in found {
        let full = root.join(sync::safe_rel(&path)?);
        let enabled = full.is_file();
        let mut h = sha2::Sha512::default();
        std::io::copy(&mut std::fs::File::open(if enabled { full.clone() } else { disabled_path(&full) })?, &mut h)?;
        let hash: String = sha2::Digest::finalize(h).iter().map(|b| format!("{b:02x}")).collect();
        hashes.push(hash.clone());
        files.push((path, known, enabled, hash));
    }
    let versions = m.version_files(&hashes)?;
    let mut ids_list: Vec<String> = files.iter().map(|f| f.1.project_id.clone()).collect();
    ids_list.sort();
    ids_list.dedup();
    let projects = m.projects(&ids_list)?;
    let mut taken = Vec::new();
    for (path, known, enabled, hash) in files {
        let (Some(v), Some(p)) = (versions.get(&hash), projects.iter().find(|p| p.id == known.project_id)) else { continue };
        let Some(kind) = kind_of(&path).and_then(Kind::parse) else { continue };
        let name = path.rsplit('/').next().unwrap_or_default().to_string();
        let fits = v.game_versions.iter().any(|g| g == mc) && (kind != Kind::Mod || loader.is_empty() || loader == "vanilla" || v.loaders.iter().any(|l| l == loader));
        let allowed = rules.allows_own(kind.project_type()) && !is_banned(banned, &p.id, &p.slug) && !rules.bans_version(&known.version_id);
        let target = if kind == Kind::Mod && !name.starts_with("user_") { format!("mods/user_{name}") } else { path.clone() };
        let enabled = enabled && allowed && (kind != Kind::Mod || fits);
        let from = root.join(sync::safe_rel(&path)?);
        let from = if from.is_file() { from } else { disabled_path(&from) };
        let to = root.join(sync::safe_rel(&target)?);
        let to = if enabled { to } else { disabled_path(&to) };
        if from != to {
            if to.exists() {
                continue;
            }
            std::fs::rename(&from, &to).context("не удалось взять файл на учёт")?;
        }
        record(root, Installed { project_id: p.id.clone(), slug: p.slug.clone(), title: p.title.clone(), version: known.version.clone(), kind, path: target.clone(), date: known.date.clone(), disabled: false })?;
        // положенная вручную версия становится действующей; дубль закреплённого мода выключит запуск
        if enabled {
            let _ = set_enabled(root, rules, &target, true);
        }
        taken.push(p.title.clone());
    }
    taken.extend(strangers);
    if !taken.is_empty() {
        ids::identify(root, m)?;
    }
    taken.sort();
    Ok(taken)
}

/// Забывает выбор игрока по файлу (при возврате к версии сборки).
pub fn forget(root: &Path, path: &str) -> Result<()> {
    if let Ok(rel) = sync::safe_rel(path) {
        let _ = std::fs::remove_file(disabled_path(&root.join(rel)));
    }
    let mut off = read_off(root);
    if off.0.remove(path).is_some() {
        write_off(root, &off)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game;
    use crate::ids;
    use crate::sync::{FileEntry, Source};
    use sha2::{Digest, Sha256};
    use std::io::Write;

    fn jar(id: &str, version: &str) -> Vec<u8> {
        let mut out = std::io::Cursor::new(Vec::new());
        let mut zip = zip::ZipWriter::new(&mut out);
        zip.start_file("META-INF/neoforge.mods.toml", zip::write::SimpleFileOptions::default()).unwrap();
        write!(zip, "[[mods]]\nmodId=\"{id}\"\ndisplayName=\"Name {id}\"\nversion=\"{version}\"\n").unwrap();
        zip.finish().unwrap();
        out.into_inner()
    }

    struct Pack(Vec<(&'static str, Vec<u8>)>);
    impl Source for Pack {
        fn manifest(&self) -> Result<Manifest> {
            let files = self.0.iter().map(|(p, data)| FileEntry { path: (*p).into(), sha256: hex::encode(Sha256::digest(data)), size: data.len() as u64, url: String::new() }).collect();
            Ok(Manifest { version: 1, build: "b".into(), revision: "r".into(), managed: vec!["mods".into()], files })
        }
        fn fetch(&self, path: &str, out: &mut dyn Write) -> Result<()> {
            Ok(out.write_all(&self.0.iter().find(|(p, _)| *p == path).context("нет файла")?.1)?)
        }
    }

    fn tmp(tag: &str) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("void-content-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        p
    }

    #[test]
    fn a_disabled_pack_mod_stays_disabled_across_updates() {
        let root = tmp("off");
        let rules = Rules { editable: vec!["mods/fast*".into()], ..Default::default() };
        let v1 = Pack(vec![("mods/fast-1.jar", jar("fast", "1")), ("mods/core.jar", jar("core", "1"))]);
        game::update(&root, &v1, &rules, &mut |_| {}).unwrap();
        assert!(set_enabled(&root, &rules, "mods/core.jar", false).is_err(), "замок");
        set_enabled(&root, &rules, "mods/fast-1.jar", false).unwrap();
        game::update(&root, &v1, &rules, &mut |_| {}).unwrap();
        game::update(&root, &v1, &rules, &mut |_| {}).unwrap();
        assert!(!root.join("mods/fast-1.jar").exists() && root.join("mods/fast-1.jar.disabled").exists());
        let rows = list(&root, &rules);
        assert_eq!(rows.iter().map(|r| (r.title.as_str(), r.version.as_str(), r.locked, r.enabled)).collect::<Vec<_>>(), vec![("Name fast", "1", false, false), ("Name core", "1", true, true)]);

        // новая версия под новым именем тоже приходит выключенной
        let v2 = Pack(vec![("mods/fast-2.jar", jar("fast", "2")), ("mods/core.jar", jar("core", "1"))]);
        game::update(&root, &v2, &rules, &mut |_| {}).unwrap();
        assert!(!root.join("mods/fast-2.jar").exists() && root.join("mods/fast-2.jar.disabled").exists());
        assert!(!root.join("mods/fast-1.jar.disabled").exists());

        // сборка заперла мод: он возвращается включённым
        game::update(&root, &v2, &Rules::default(), &mut |_| {}).unwrap();
        assert!(root.join("mods/fast-2.jar").exists() && !root.join("mods/fast-2.jar.disabled").exists());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn enabling_and_resetting_leave_one_file() {
        let root = tmp("reset");
        let rules = Rules { editable: vec!["mods/fast*".into()], ..Default::default() };
        let v1 = Pack(vec![("mods/fast-1.jar", jar("fast", "1"))]);
        game::update(&root, &v1, &rules, &mut |_| {}).unwrap();
        set_enabled(&root, &rules, "mods/fast-1.jar", false).unwrap();
        set_enabled(&root, &rules, "mods/fast-1.jar", true).unwrap();
        game::update(&root, &v1, &rules, &mut |_| {}).unwrap();
        assert!(root.join("mods/fast-1.jar").exists());
        set_enabled(&root, &rules, "mods/fast-1.jar", false).unwrap();
        crate::files::reset(&root, &v1, "mods/fast-1.jar").unwrap();
        assert!(root.join("mods/fast-1.jar").exists() && !root.join("mods/fast-1.jar.disabled").exists());
        game::update(&root, &v1, &rules, &mut |_| {}).unwrap();
        assert!(root.join("mods/fast-1.jar").exists());
        let _ = std::fs::remove_dir_all(root);
    }

    /// Фальшивый Modrinth, который знает только перечисленные файлы.
    fn hashes_server(known: Vec<(Vec<u8>, &'static str, &'static str, &'static str)>) -> String {
        let body: serde_json::Map<String, serde_json::Value> = known
            .into_iter()
            .map(|(data, project, version, date)| {
                let hash: String = sha2::Sha512::digest(&data).iter().map(|b| format!("{b:02x}")).collect();
                (hash, serde_json::json!({ "id": format!("{project}-{version}"), "project_id": project, "version_number": version, "date_published": date, "files": [], "game_versions": [date], "loaders": ["neoforge"] }))
            })
            .collect();
        let projects: Vec<serde_json::Value> = body.values().map(|v| serde_json::json!({ "id": v["project_id"], "slug": v["project_id"], "title": format!("Title {}", v["project_id"].as_str().unwrap()) })).collect();
        let body = serde_json::to_vec(&body).unwrap();
        let projects = serde_json::to_vec(&projects).unwrap();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for mut s in listener.incoming().flatten() {
                let mut buf = [0u8; 16384];
                let _ = std::io::Read::read(&mut s, &mut buf);
                let body = if buf.starts_with(b"GET /projects") { &projects } else { &body };
                let head = format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = s.write_all(head.as_bytes());
                let _ = s.write_all(body);
            }
        });
        url
    }

    fn player_mod(root: &Path, path: &str, data: &[u8], project: &str, version: &str) {
        std::fs::write(root.join(path), data).unwrap();
        let mut all = list_installed(root);
        all.push(crate::modrinth::Installed { project_id: project.into(), slug: project.into(), title: "Fast".into(), version: version.into(), kind: crate::modrinth::Kind::Mod, path: path.into(), date: format!("2026-0{version}-01"), disabled: false });
        std::fs::write(root.join(".vrpg/content.json"), serde_json::to_string(&all).unwrap()).unwrap();
    }

    fn state(root: &Path, names: &[&str]) -> Vec<bool> {
        names.iter().map(|n| root.join("mods").join(n).is_file()).collect()
    }

    #[test]
    fn a_pack_file_without_a_link_is_recognised() {
        let root = tmp("ids");
        let v1 = Pack(vec![("mods/voice.jar", jar("voicechat", "1")), ("mods/own.jar", jar("own", "1"))]);
        game::update(&root, &v1, &Rules::default(), &mut |_| {}).unwrap();
        let url = hashes_server(vec![(jar("voicechat", "1"), "VOICE", "1", "2026-01-01")]);
        ids::identify(&root, &crate::modrinth::Modrinth::with_base(&url).unwrap()).unwrap();
        assert_eq!(ids::have_projects(&root), HashSet::from(["VOICE".to_string()]));
        assert_eq!(locked_projects(&root, &Rules::default()), HashSet::from(["VOICE".to_string()]));
        // подменённый файл больше не выдаётся за узнанный
        std::fs::write(root.join("mods/voice.jar"), b"other bytes").unwrap();
        assert!(ids::have_projects(&root).is_empty());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_mod_removed_from_the_pack_is_deleted_even_when_mods_are_editable() {
        let root = tmp("dropped-by-pack");
        let rules = crate::modrinth::with_user_areas(Rules { editable: vec!["mods/**".into()], allow_unknown_mods: true, ..Default::default() });
        let v1 = Pack(vec![("mods/core.jar", jar("core", "1")), ("mods/on.jar", jar("on", "1")), ("mods/off.jar", jar("off", "1"))]);
        game::update(&root, &v1, &rules, &mut |_| {}).unwrap();
        set_enabled(&root, &rules, "mods/off.jar", false).unwrap();
        std::fs::write(root.join("mods/user_mine.jar"), jar("mine", "1")).unwrap();

        let v2 = Pack(vec![("mods/core.jar", jar("core", "1"))]);
        let (_, report) = game::update(&root, &v2, &rules, &mut |_| {}).unwrap();
        assert_eq!(report.removed, 2);
        assert_eq!(state(&root, &["core.jar", "on.jar", "off.jar", "user_mine.jar"]), [true, false, false, true]);
        assert!(!root.join("mods/off.jar.disabled").exists());

        // положенный снова вручную остаётся и удаляется из вкладки
        std::fs::write(root.join("mods/on.jar"), jar("on", "1")).unwrap();
        game::update(&root, &v2, &rules, &mut |_| {}).unwrap();
        assert!(list(&root, &rules).iter().any(|r| r.path == "mods/on.jar" && r.removable));
        assert!(remove(&root, "mods/core.jar").is_err());
        remove(&root, "mods/on.jar").unwrap();
        assert!(!root.join("mods/on.jar").exists());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn removed_mods_are_found_without_history_and_leave_a_version_enabled() {
        let root = tmp("dropped-history");
        let rules = crate::modrinth::with_user_areas(Rules { editable: vec!["mods/**".into()], ..Default::default() });
        let v1 = Pack(vec![("mods/gone.jar", jar("gone", "1")), ("mods/bad-1.jar", jar("bad", "1")), ("mods/bad-2.jar", jar("bad", "2"))]);
        game::update(&root, &v1, &rules, &mut |_| {}).unwrap();
        set_enabled(&root, &rules, "mods/bad-2.jar", false).unwrap();
        assert_eq!(state(&root, &["bad-1.jar", "bad-2.jar"]), [true, false]);
        std::fs::remove_file(root.join(HISTORY_FILE)).unwrap();

        let v2 = Pack(vec![("mods/bad-2.jar", jar("bad", "2"))]);
        game::update(&root, &v2, &rules, &mut |_| {}).unwrap();
        assert_eq!(state(&root, &["gone.jar", "bad-1.jar", "bad-2.jar"]), [false, false, true]);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn several_versions_make_one_row_with_one_enabled() {
        let root = tmp("versions");
        let rules = crate::modrinth::with_user_areas(Rules { editable: vec!["mods/fast*".into()], ..Default::default() });
        let v1 = Pack(vec![("mods/fast-1.jar", jar("fast", "1"))]);
        game::update(&root, &v1, &rules, &mut |_| {}).unwrap();
        player_mod(&root, "mods/user_fast-3.jar", &jar("fast", "3"), "FAST", "3");
        player_mod(&root, "mods/user_fast-2.jar", &jar("fast", "2"), "FAST", "2");
        let names = ["fast-1.jar", "user_fast-2.jar", "user_fast-3.jar"];

        set_enabled(&root, &rules, "mods/user_fast-2.jar", true).unwrap();
        assert_eq!(state(&root, &names), [false, true, false]);
        game::update(&root, &v1, &rules, &mut |_| {}).unwrap();
        assert_eq!(state(&root, &names), [false, true, false]);
        let rows = list(&root, &rules);
        assert_eq!(rows.len(), 1);
        assert!(rows[0].pack && !rows[0].locked && rows[0].enabled);
        assert_eq!(rows[0].path, "mods/user_fast-2.jar");
        assert_eq!(rows[0].versions.iter().map(|v| v.version.as_str()).collect::<Vec<_>>(), ["3", "2", "1"]);

        // выключить и включить: выбранная версия та же
        set_enabled(&root, &rules, "mods/user_fast-2.jar", false).unwrap();
        assert_eq!(state(&root, &names), [false, false, false]);
        assert_eq!(list(&root, &rules)[0].path, "mods/user_fast-2.jar");

        // новая версия сборки не отменяет выбор игрока
        set_enabled(&root, &rules, "mods/user_fast-2.jar", true).unwrap();
        let v2 = Pack(vec![("mods/fast-4.jar", jar("fast", "4"))]);
        game::update(&root, &v2, &rules, &mut |_| {}).unwrap();
        assert!(!root.join("mods/fast-4.jar").exists() && root.join("mods/user_fast-2.jar").is_file());

        // удаление одной версии не трогает другую
        crate::modrinth::uninstall_file(&root, "mods/user_fast-3.jar").unwrap();
        assert_eq!(list_installed(&root).len(), 1);
        assert!(root.join("mods/user_fast-2.jar").is_file());

        // закреплённый сборкой мод: копию игрока включить нельзя
        let strict = crate::modrinth::with_user_areas(Rules::default());
        game::update(&root, &v2, &strict, &mut |_| {}).unwrap();
        assert!(root.join("mods/fast-4.jar").is_file() && !root.join("mods/user_fast-2.jar").exists());
        assert!(set_enabled(&root, &strict, "mods/user_fast-2.jar", true).is_err());
        assert!(set_enabled(&root, &strict, "mods/fast-4.jar", false).is_err());
        assert!(list(&root, &strict).iter().all(|r| r.versions.is_empty()));
        let _ = std::fs::remove_dir_all(root);
    }


    #[test]
    fn forbidden_own_content_is_switched_off_not_deleted() {
        let root = tmp("forbid");
        let open = crate::modrinth::with_user_areas(Rules { allow_unknown_mods: true, ..Default::default() });
        let v1 = Pack(vec![("mods/core.jar", jar("core", "1"))]);
        game::update(&root, &v1, &open, &mut |_| {}).unwrap();
        std::fs::create_dir_all(root.join("resourcepacks/folder")).unwrap();
        std::fs::write(root.join("resourcepacks/folder/pack.mcmeta"), b"{}").unwrap();
        std::fs::write(root.join("resourcepacks/own.zip"), b"z").unwrap();
        std::fs::write(root.join("mods/user_x.jar"), jar("x", "1")).unwrap();

        let strict = Rules { no_user_mods: true, no_user_resourcepacks: true, ..open.clone() };
        game::update(&root, &v1, &strict, &mut |_| {}).unwrap();
        assert!(root.join("mods/core.jar").is_file());
        assert!(!root.join("mods/user_x.jar").exists() && root.join("mods/user_x.jar.disabled").is_file());
        assert!(!root.join("resourcepacks/own.zip").exists() && root.join("resourcepacks/own.zip.disabled").is_file());
        assert!(!root.join("resourcepacks/folder").exists());
        assert!(set_enabled(&root, &strict, "mods/user_x.jar", true).is_err());

        game::update(&root, &v1, &open, &mut |_| {}).unwrap();
        assert!(root.join("resourcepacks/folder/pack.mcmeta").is_file());
        set_enabled(&root, &open, "mods/user_x.jar", true).unwrap();
        assert!(root.join("mods/user_x.jar").is_file());
        let _ = std::fs::remove_dir_all(root);
    }


    #[test]
    fn a_hand_dropped_file_from_modrinth_is_adopted() {
        let root = tmp("adopt");
        let rules = crate::modrinth::with_user_areas(Rules::default());
        let v1 = Pack(vec![("mods/core.jar", jar("core", "1"))]);
        game::update(&root, &v1, &rules, &mut |_| {}).unwrap();
        std::fs::write(root.join("mods/dropped.jar"), jar("map", "1")).unwrap();
        std::fs::write(root.join("mods/old.jar"), jar("old", "1")).unwrap();
        std::fs::write(root.join("mods/unknown.jar"), jar("mystery", "1")).unwrap();
        // «дата» здесь играет роль версии Minecraft, под которую собран файл
        let url = hashes_server(vec![(jar("map", "1"), "MAP", "1", "26.4.1"), (jar("old", "1"), "OLD", "1", "1.20")]);
        let m = crate::modrinth::Modrinth::with_base(&url).unwrap();
        let taken = adopt(&root, &m, &rules, "26.4.1", "neoforge", &[]).unwrap();
        assert_eq!(taken, ["Title MAP", "Title OLD", "unknown.jar"]);
        game::update(&root, &v1, &rules, &mut |_| {}).unwrap();
        assert!(root.join("mods/user_dropped.jar").is_file(), "подхваченный мод переживает запуск");
        assert!(root.join("mods/user_old.jar.disabled").is_file(), "не та версия игры — выключен");
        assert!(root.join("mods/user_unknown.jar.disabled").is_file(), "неизвестное сохраняется выключенным");
        assert!(list(&root, &rules).iter().any(|r| r.title == "Title MAP" && r.removable));
        // файл сборки своим не считается, даже когда из неё убран
        assert!(read_history(&root).contains("mods/core.jar"));
        let _ = std::fs::remove_dir_all(root);
    }


    #[test]
    fn a_banned_version_is_switched_off() {
        let root = tmp("banned");
        let open = crate::modrinth::with_user_areas(Rules::default());
        let v1 = Pack(vec![("mods/core.jar", jar("core", "1"))]);
        game::update(&root, &v1, &open, &mut |_| {}).unwrap();
        std::fs::write(root.join("mods/user_map.jar"), jar("map", "1")).unwrap();
        std::fs::write(root.join("mods/user_xray.jar"), jar("xray", "1")).unwrap();
        let url = hashes_server(vec![(jar("map", "1"), "MAP", "1", "26.4.1")]);
        ids::identify(&root, &crate::modrinth::Modrinth::with_base(&url).unwrap()).unwrap();
        let mut rules = open.clone();
        rules.banned_versions = vec![crate::api::BannedVersion { id: "MAP-1".into(), ..Default::default() }];
        rules.banned_mods = vec!["xray".into()];
        game::update(&root, &v1, &rules, &mut |_| {}).unwrap();
        assert!(root.join("mods/user_map.jar.disabled").is_file() && root.join("mods/user_xray.jar.disabled").is_file());
        assert!(set_enabled(&root, &rules, "mods/user_map.jar", true).is_err());
        set_enabled(&root, &open, "mods/user_map.jar", true).unwrap();
        let _ = std::fs::remove_dir_all(root);
    }


    #[test]
    fn a_dropped_mod_survives_when_modrinth_is_down() {
        let root = tmp("offline");
        let rules = crate::modrinth::with_user_areas(Rules::default());
        let v1 = Pack(vec![("mods/core.jar", jar("core", "1"))]);
        game::update(&root, &v1, &rules, &mut |_| {}).unwrap();
        let dead = crate::modrinth::Modrinth::with_base("http://127.0.0.1:1").unwrap();
        assert!(adopt(&root, &dead, &rules, "26.4.1", "neoforge", &[]).unwrap().is_empty(), "нечего подхватывать — сеть не нужна");
        std::fs::write(root.join("mods/dropped.jar"), jar("map", "1")).unwrap();
        assert!(adopt(&root, &dead, &rules, "26.4.1", "neoforge", &[]).is_err());
        assert_eq!(park_unchecked(&root).unwrap(), ["dropped.jar"]);
        game::update(&root, &v1, &rules, &mut |_| {}).unwrap();
        assert!(root.join("mods/user_dropped.jar.disabled").is_file());
        let _ = std::fs::remove_dir_all(root);
    }


    #[test]
    fn unknown_mods_follow_the_switch() {
        let root = tmp("unknown");
        let strict = crate::modrinth::with_user_areas(Rules::default());
        let allow = Rules { allow_unknown_mods: true, ..strict.clone() };
        let v1 = Pack(vec![("mods/core.jar", jar("core", "1"))]);
        game::update(&root, &v1, &strict, &mut |_| {}).unwrap();
        std::fs::write(root.join("mods/mine.jar"), jar("mine", "1")).unwrap();
        let m = crate::modrinth::Modrinth::with_base(&hashes_server(vec![])).unwrap();

        assert_eq!(adopt(&root, &m, &allow, "26.4.1", "neoforge", &[]).unwrap(), ["mine.jar"]);
        game::update(&root, &v1, &allow, &mut |_| {}).unwrap();
        assert!(root.join("mods/user_mine.jar").is_file());
        assert!(list(&root, &allow).iter().any(|r| r.unknown && r.removable && r.enabled));

        // галочку сняли: мод остаётся, но не загружается
        game::update(&root, &v1, &strict, &mut |_| {}).unwrap();
        assert!(root.join("mods/user_mine.jar.disabled").is_file());
        assert!(set_enabled(&root, &strict, "mods/user_mine.jar", true).is_err());
        set_enabled(&root, &allow, "mods/user_mine.jar", true).unwrap();

        // запрет по mod id действует и при разрешённых неизвестных
        let banned = Rules { banned_mods: vec!["mine".into()], ..allow.clone() };
        game::update(&root, &v1, &banned, &mut |_| {}).unwrap();
        assert!(root.join("mods/user_mine.jar.disabled").is_file());

        remove(&root, "mods/user_mine.jar").unwrap();
        assert!(!root.join("mods/user_mine.jar.disabled").exists());
        let _ = std::fs::remove_dir_all(root);
    }

}
