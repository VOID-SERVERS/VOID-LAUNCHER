//! Удаление установленной сборки. Папку сборки игрок может указать сам, поэтому каталог целиком не сносится:
//! убираются только файлы из манифеста и то, что создают лаунчер и игра. Чужое остаётся на месте.

use anyhow::{Context, Result, bail};
use std::path::Path;

/// Служебное и производное: восстанавливается при следующей установке.
const PROGRAM: &[&str] =
    &[".vrpg", ".safe-mode", ".cache", ".steamcraft", "mods", "config", "defaultconfigs", "downloads", "logs", "crash-reports", "natives", "launch.json", "steam_appid.txt"];

/// То, что появилось у игрока: удаляется только по его просьбе.
const PERSONAL: &[&str] = &["saves", "screenshots", "resourcepacks", "shaderpacks", "schematics", "options.txt", "servers.dat", "servers.dat_old", "usercache.json", "command_history.txt"];

/// Удаляет сборку из `root`. С `personal` также миры, скриншоты, пакеты и настройки игры.
pub fn uninstall(root: &Path, personal: bool) -> Result<()> {
    if crate::game::read_state(root).is_none() {
        bail!("сборка здесь не установлена");
    }
    if let Some(manifest) = crate::files::read_manifest(root) {
        for f in &manifest.files {
            let rel = crate::sync::safe_rel(&f.path)?;
            // файл из списка игрока (options.txt, пакеты ресурсов) не трогаем без просьбы
            let first = rel.components().next().map(|c| c.as_os_str().to_string_lossy().into_owned()).unwrap_or_default();
            if !personal && PERSONAL.contains(&first.as_str()) {
                continue;
            }
            remove(&root.join(&rel))?;
            let mut dir = root.join(&rel);
            // опустевшие каталоги сборки убираем, но не выше корня
            while dir.pop() && dir != root && std::fs::remove_dir(&dir).is_ok() {}
        }
    }
    let extra: &[&str] = if personal { PERSONAL } else { &[] };
    // `.vrpg` последним: если что-то занято, удаление можно повторить
    for name in PROGRAM.iter().skip(1).chain(extra).chain(&PROGRAM[..1]) {
        remove(&root.join(name))?;
    }
    let _ = std::fs::remove_dir(root);
    Ok(())
}

/// Общее для всех сборок: файлы Minecraft, установленная лаунчером Java и обложки. Всё скачивается заново.
const SHARED: &[&str] = &["minecraft", "runtimes", "covers"];

/// Сколько места занимает общее в каталоге данных лаунчера.
pub fn shared_size(data: &Path) -> u64 {
    fn size(path: &Path) -> u64 {
        let Ok(meta) = std::fs::symlink_metadata(path) else { return 0 };
        if !meta.is_dir() {
            return meta.len();
        }
        std::fs::read_dir(path).map(|dir| dir.flatten().map(|e| size(&e.path())).sum()).unwrap_or(0)
    }
    SHARED.iter().map(|name| size(&data.join(name))).sum()
}

/// Удаляет общее. Сборки, настройки лаунчера и привязка устройства остаются.
pub fn clear_shared(data: &Path) -> Result<()> {
    SHARED.iter().try_for_each(|name| remove(&data.join(name)))
}

fn remove(path: &Path) -> Result<()> {
    let Ok(meta) = std::fs::symlink_metadata(path) else { return Ok(()) };
    let result = if meta.is_dir() { std::fs::remove_dir_all(path) } else { std::fs::remove_file(path) };
    result.with_context(|| format!("не удалось удалить {}: закройте игру и повторите", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn installed(name: &str) -> std::path::PathBuf {
        let root = std::env::temp_dir().join(format!("void-uninstall-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for f in [".vrpg/state.json", "mods/a.jar", "logs/latest.log", "saves/w/level.dat", "options.txt", "мои заметки.txt"] {
            let p = root.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, r#"{"revision":"r"}"#).unwrap();
        }
        root
    }

    #[test]
    fn keeps_personal_and_unknown_files() {
        let root = installed("keep");
        uninstall(&root, false).unwrap();
        assert!(!root.join("mods").exists() && !root.join(".vrpg").exists() && !root.join("logs").exists());
        assert!(root.join("saves/w/level.dat").is_file() && root.join("options.txt").is_file() && root.join("мои заметки.txt").is_file());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn removes_personal_on_request_but_never_unknown() {
        let root = installed("all");
        uninstall(&root, true).unwrap();
        assert!(!root.join("saves").exists() && !root.join("options.txt").exists());
        assert!(root.join("мои заметки.txt").is_file());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn clears_only_shared_data() {
        let data = std::env::temp_dir().join(format!("void-shared-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        for f in ["minecraft/libraries/a.jar", "runtimes/25/bin/java", "instances/b/mods/m.jar", "config.json"] {
            let p = data.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "12345").unwrap();
        }
        assert_eq!(shared_size(&data), 10);
        clear_shared(&data).unwrap();
        assert_eq!(shared_size(&data), 0);
        assert!(data.join("instances/b/mods/m.jar").is_file() && data.join("config.json").is_file());
        std::fs::remove_dir_all(&data).unwrap();
    }

    #[test]
    fn refuses_folder_without_installation() {
        let root = installed("none");
        std::fs::remove_dir_all(root.join(".vrpg")).unwrap();
        assert!(uninstall(&root, true).is_err());
        assert!(root.join("mods/a.jar").is_file());
        std::fs::remove_dir_all(&root).unwrap();
    }
}
