//! Вкладка «Файлы»: что входит в сборку, что игрок может менять, и сброс файла к версии сборки.

use crate::api::Rules;
use crate::sync::{self, Manifest, Plan, Source};
use anyhow::{Context, Result};
use serde::Serialize;
use std::path::Path;

const MANIFEST_FILE: &str = ".vrpg/manifest.json";

#[derive(Debug, Serialize, PartialEq)]
pub struct FileRow {
    pub path: String,
    /// Верхний каталог (`mods`, `config`) или пусто для файлов в корне.
    pub category: String,
    /// Игрок не может менять: при запуске файл вернётся к версии сборки.
    pub locked: bool,
    /// Файл добавлен игроком, в сборке его нет.
    pub own: bool,
}

pub fn save_manifest(root: &Path, m: &Manifest) -> Result<()> {
    let p = root.join(MANIFEST_FILE);
    std::fs::create_dir_all(p.parent().unwrap())?;
    std::fs::write(p, serde_json::to_string(m)?)?;
    Ok(())
}

pub fn read_manifest(root: &Path) -> Option<Manifest> {
    serde_json::from_str(&std::fs::read_to_string(root.join(MANIFEST_FILE)).ok()?).ok()
}

fn category(p: &str) -> String {
    p.split_once('/').map(|(c, _)| c.to_string()).unwrap_or_default()
}

/// Файлы сборки и свои файлы игрока в управляемых каталогах и в `mods`, `resourcepacks`, `shaderpacks`.
pub fn list(root: &Path, rules: &Rules) -> Vec<FileRow> {
    let Some(m) = read_manifest(root) else { return Vec::new() };
    let mut rows: Vec<FileRow> = m
        .files
        .iter()
        .map(|f| FileRow { category: category(&f.path), locked: !sync::keeps_edits(rules, &f.path), own: false, path: f.path.clone() })
        .collect();
    let known: std::collections::HashSet<&str> = m.files.iter().map(|f| f.path.as_str()).collect();
    let mut dirs: Vec<&str> = m.managed.iter().map(String::as_str).chain(["mods", "resourcepacks", "shaderpacks"]).collect();
    dirs.sort_unstable();
    dirs.dedup();
    for dir in dirs {
        let Ok(rel) = sync::safe_rel(dir) else { continue };
        let mut found = Vec::new();
        sync::walk(&root.join(rel), root, &mut found);
        for p in found {
            if !known.contains(p.as_str()) && sync::is_editable(rules, &p) {
                rows.push(FileRow { category: category(&p), locked: false, own: true, path: p });
            }
        }
    }
    // по группам: иначе файлы из корня разрывали бы каталоги
    rows.sort_by(|a, b| (&a.category, &a.path).cmp(&(&b.category, &b.path)));
    rows.dedup_by(|a, b| a.path == b.path);
    rows
}

/// Возвращает файл сборки к эталонной версии.
pub fn reset(root: &Path, src: &dyn Source, rel: &str) -> Result<()> {
    let m = read_manifest(root).context("сборка ещё не установлена")?;
    let entry = m.files.into_iter().find(|f| f.path == rel).context("этого файла нет в сборке")?;
    let plan = Plan { download: vec![entry], ..Default::default() };
    sync::apply(root, &plan, src, &mut |_| {})?;
    crate::content::forget(root, rel)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game;
    use sha2::{Digest, Sha256};

    struct Mem;
    impl Source for Mem {
        fn manifest(&self) -> Result<Manifest> {
            let f = |p: &str| sync::FileEntry { path: p.into(), sha256: hex::encode(Sha256::digest(b"base")), size: 4, url: String::new() };
            Ok(Manifest { version: 1, build: "b".into(), revision: "r".into(), managed: vec!["mods".into()], files: vec![f("mods/a.jar"), f("options.txt"), f("config/x.toml")] })
        }
        fn fetch(&self, _: &str, out: &mut dyn std::io::Write) -> Result<()> {
            out.write_all(b"base")?;
            Ok(())
        }
    }

    #[test]
    fn update_applies_a_line_lock_when_nothing_else_is_pending() {
        struct One;
        impl Source for One {
            fn manifest(&self) -> Result<Manifest> {
                let f = sync::FileEntry { path: "options.txt".into(), sha256: hex::encode(Sha256::digest(b"fov:1\n")), size: 6, url: String::new() };
                Ok(Manifest { version: 1, build: "b".into(), revision: "r".into(), managed: vec![], files: vec![f] })
            }
            fn fetch(&self, _: &str, out: &mut dyn std::io::Write) -> Result<()> {
                Ok(out.write_all(b"fov:1\n")?)
            }
        }
        let root = std::env::temp_dir().join(format!("void-linelock-{}", std::process::id()));
        let mut rules = Rules { editable: vec!["options.txt".into()], ..Default::default() };
        game::update(&root, &One, &rules, &mut |_| {}).unwrap();
        std::fs::write(root.join("options.txt"), "fov:9\n").unwrap();
        rules.locked.push("options.txt#fov".into());
        game::update(&root, &One, &rules, &mut |_| {}).unwrap();
        assert_eq!(std::fs::read_to_string(root.join("options.txt")).unwrap(), "fov:1\n");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn locked_mask_keeps_player_mods() {
        let root = std::env::temp_dir().join(format!("void-locked-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let rules = crate::modrinth::with_user_areas(Rules { locked: vec!["mods/**".into()], allow_unknown_mods: true, ..Default::default() });
        game::update(&root, &Mem, &rules, &mut |_| {}).unwrap();
        std::fs::write(root.join("mods/user_x.jar"), "mine").unwrap();
        std::fs::write(root.join("mods/user_y.jar.disabled"), "mine").unwrap();
        std::fs::write(root.join("mods/a.jar"), "hack").unwrap();
        game::update(&root, &Mem, &rules, &mut |_| {}).unwrap();
        assert!(root.join("mods/user_x.jar").is_file() && root.join("mods/user_y.jar.disabled").is_file());
        assert_eq!(std::fs::read_to_string(root.join("mods/a.jar")).unwrap(), "base");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn list_marks_locks_and_reset_restores() {
        let root = std::env::temp_dir().join(format!("void-files-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let rules = Rules { editable: vec!["options.txt".into(), "config/**".into(), "mods/user_*.jar".into()], locked: vec!["config/x.toml".into()], ..Default::default() };
        game::update(&root, &Mem, &rules, &mut |_| {}).unwrap();
        std::fs::write(root.join("mods/user_m.jar"), "mine").unwrap();
        let rows = list(&root, &rules);
        let row = |p: &str| rows.iter().find(|r| r.path == p).unwrap();
        assert!(row("mods/a.jar").locked && !row("options.txt").locked);
        assert!(row("config/x.toml").locked, "locked сильнее editable");
        assert!(row("mods/user_m.jar").own);
        std::fs::write(root.join("options.txt"), "changed").unwrap();
        reset(&root, &Mem, "options.txt").unwrap();
        assert_eq!(std::fs::read_to_string(root.join("options.txt")).unwrap(), "base");
        assert!(reset(&root, &Mem, "../x").is_err());
        let stop = std::sync::atomic::AtomicBool::new(true);
        std::fs::remove_file(root.join("mods/a.jar")).unwrap();
        let err = game::update_cancellable(&root, &Mem, &rules, &mut |_| {}, &stop).unwrap_err();
        assert!(format!("{err:#}").contains(game::CANCELLED), "{err:#}");
        let _ = std::fs::remove_dir_all(root);
    }
}
