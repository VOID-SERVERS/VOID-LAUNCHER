//! Вкладка «Контент»: всё, что лежит в `mods`, `resourcepacks` и `shaderpacks`, — и из сборки, и своё, — и
//! выключение того, что выключать можно. Выключенный файл переименовывается в `<имя>.disabled`: игра его не берёт.
//!
//! Выбор игрока по файлам сборки запоминается в `.vrpg/off.json`: при обновлении мода файл получает новое имя,
//! и без этой записи новая версия включилась бы сама.

use crate::api::Rules;
use crate::files::read_manifest;
use crate::modrinth::{disabled_path, list_installed, mod_info};
use crate::sync::{self, Manifest};
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::Path;

const OFF_FILE: &str = ".vrpg/off.json";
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
    /// Для установленного из Modrinth — идентификатор проекта (такое можно удалить).
    pub project_id: String,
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

fn kind_of(path: &str) -> Option<&'static str> {
    let (dir, kind) = KINDS.iter().find(|(dir, _)| path.starts_with(dir))?;
    let name = &path[dir.len()..];
    // только сами паки: настройки шейдеров и распакованные каталоги сюда не попадают
    let lower = name.to_ascii_lowercase();
    let fits = if *kind == "mod" { lower.ends_with(".jar") } else { lower.ends_with(".zip") };
    (!name.contains('/') && fits).then_some(*kind)
}

/// Всё содержимое трёх каталогов, по одной строке на файл.
pub fn list(root: &Path, rules: &Rules) -> Vec<Item> {
    let pack: HashSet<String> = read_manifest(root).map(|m| m.files.into_iter().map(|f| f.path.replace('\\', "/")).collect()).unwrap_or_default();
    let installed = list_installed(root);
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
            if let Some(i) = record {
                (title, version) = (i.title.clone(), i.version.clone());
            } else if kind == "mod" {
                if let Some(info) = mod_info(if enabled { &full } else { &off }) {
                    (title, version) = (info.name.unwrap_or(title), info.version.unwrap_or_default());
                }
            }
            Some(Item {
                locked: from_pack && !sync::keeps_edits(rules, &path),
                pack: from_pack,
                project_id: record.map(|i| i.project_id.clone()).unwrap_or_default(),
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

/// Включает или выключает файл. Файл сборки под замком выключить нельзя.
pub fn set_enabled(root: &Path, rules: &Rules, path: &str, enabled: bool) -> Result<()> {
    if kind_of(path).is_none() {
        bail!("этот файл выключить нельзя");
    }
    let full = root.join(sync::safe_rel(path)?);
    let off_path = disabled_path(&full);
    let from_pack = read_manifest(root).is_some_and(|m| m.files.iter().any(|f| f.path == path));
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
}
