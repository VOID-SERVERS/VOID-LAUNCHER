//! Что за файлы лежат в сборке: каждый мод, ресурспак и шейдер узнаётся на Modrinth по sha512.
//! Так распознаются и файлы, которые пришли со сборкой без ссылки на Modrinth или положены вручную.
//!
//! Результат лежит в `.vrpg/ids.json`: список вкладки читает только его и в сеть не ходит.

use crate::content::kind_of;
use crate::modrinth::{Modrinth, disabled_path, list_installed, pack_projects};
use crate::sync;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha512};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::time::UNIX_EPOCH;

const FILE: &str = ".vrpg/ids.json";

/// Версия проекта на Modrinth, которой соответствует файл.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Known {
    pub project_id: String,
    pub version_id: String,
    pub version: String,
    /// Дата публикации (ISO 8601).
    pub date: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
struct Stamp {
    size: u64,
    mtime: u64,
    sha512: String,
}

#[derive(Debug, Serialize, Deserialize, Default)]
struct Cache {
    /// По пути без `.disabled`: переименование не меняет ни размер, ни время файла.
    files: BTreeMap<String, Stamp>,
    /// `null` — на Modrinth такого файла нет, повторно не спрашиваем.
    versions: BTreeMap<String, Option<Known>>,
}

fn read(root: &Path) -> Cache {
    std::fs::read_to_string(root.join(FILE)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

/// Файл по пути сборки: включённый или выключенный.
fn actual(root: &Path, path: &str) -> Option<std::path::PathBuf> {
    let full = root.join(sync::safe_rel(path).ok()?);
    if full.is_file() {
        return Some(full);
    }
    Some(disabled_path(&full)).filter(|p| p.is_file())
}

fn stat(p: &Path) -> Option<(u64, u64)> {
    let m = std::fs::metadata(p).ok()?;
    Some((m.len(), m.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_nanos() as u64))
}

/// Узнанные файлы: путь → версия. Изменившийся после проверки файл сюда не попадает.
pub fn known(root: &Path) -> HashMap<String, Known> {
    let cache = read(root);
    cache
        .files
        .iter()
        .filter(|(path, s)| actual(root, path).and_then(|p| stat(&p)) == Some((s.size, s.mtime)))
        .filter_map(|(path, s)| Some((path.clone(), cache.versions.get(&s.sha512)?.clone()?)))
        .collect()
}

/// Досчитывает суммы новых файлов и спрашивает о них Modrinth.
pub fn identify(root: &Path, m: &Modrinth) -> Result<()> {
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let old = read(root);
    let mut cache = Cache { files: BTreeMap::new(), versions: old.versions };
    for dir in ["mods", "resourcepacks", "shaderpacks"] {
        let mut found = Vec::new();
        sync::walk(&root.join(dir), root, &mut found);
        for p in found {
            let path = p.strip_suffix(".disabled").unwrap_or(&p).to_string();
            if kind_of(&path).is_none() {
                continue;
            }
            let Some(file) = actual(root, &path) else { continue };
            let Some((size, mtime)) = stat(&file) else { continue };
            let sha512 = match old.files.get(&path) {
                Some(s) if (s.size, s.mtime) == (size, mtime) => s.sha512.clone(),
                _ => {
                    let mut h = Sha512::new();
                    std::io::copy(&mut std::fs::File::open(&file)?, &mut h)?;
                    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
                }
            };
            cache.files.insert(path, Stamp { size, mtime, sha512 });
        }
    }
    let ask: Vec<String> = cache.files.values().map(|s| s.sha512.clone()).filter(|h| !cache.versions.contains_key(h)).collect::<HashSet<_>>().into_iter().collect();
    // суммы сохраняются и без сети, а ответы Modrinth добавятся в следующий раз
    let asked = if ask.is_empty() { Ok(HashMap::new()) } else { m.version_files(&ask) };
    if let Ok(found) = &asked {
        for h in ask {
            let v = found.get(&h).map(|v| Known { project_id: v.project_id.clone(), version_id: v.id.clone(), version: v.version_number.clone(), date: v.date_published.clone() });
            cache.versions.insert(h, v);
        }
    }
    let file = root.join(FILE);
    std::fs::create_dir_all(file.parent().unwrap())?;
    let part = file.with_extension("part");
    std::fs::write(&part, serde_json::to_string(&cache)?)?;
    std::fs::rename(part, file)?;
    asked.map(|_| ())
}

/// Проекты, которые уже есть: по ссылкам сборки, по записям об установке и по самим файлам.
pub fn have_projects(root: &Path) -> HashSet<String> {
    let mut have = pack_projects(root);
    have.extend(list_installed(root).into_iter().filter(|i| actual(root, &i.path).is_some()).map(|i| i.project_id));
    have.extend(known(root).into_values().map(|k| k.project_id));
    have
}
