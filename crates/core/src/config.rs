//! Настройки лаунчера (файл `config.json` в каталоге данных пользователя). Секретов здесь нет.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Как запускать игру. Пока это внешняя команда (на этапе каркаса: профиль Prism для разработки);
/// собственная установка Minecraft, NeoForge и сборки появится вместе с менеджером сборок.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct LaunchSettings {
    pub program: String,
    #[serde(default)]
    pub args: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Config {
    /// Адрес панели, например `https://panel.example`. Переменная окружения `VRPG_PANEL_URL` его переопределяет.
    #[serde(default)]
    pub panel_url: String,
    #[serde(default)]
    pub launch: LaunchSettings,
}

impl Config {
    /// Каталог данных лаунчера: `%APPDATA%\vrpg-launcher` (Windows), `~/.local/share/vrpg-launcher` (Linux).
    pub fn dir() -> Result<PathBuf> {
        Ok(dirs::data_dir().context("не найден каталог данных пользователя")?.join("vrpg-launcher"))
    }

    pub fn path() -> Result<PathBuf> {
        Ok(Self::dir()?.join("config.json"))
    }

    pub fn load_from(path: &Path) -> Result<Self> {
        match std::fs::read_to_string(path) {
            Ok(text) => serde_json::from_str(&text).with_context(|| format!("повреждён файл {}", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e).with_context(|| format!("не удалось прочитать {}", path.display())),
        }
    }

    pub fn load() -> Result<Self> {
        Self::load_from(&Self::path()?)
    }

    pub fn save_to(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, serde_json::to_string_pretty(self)?).with_context(|| format!("не удалось записать {}", path.display()))
    }

    /// Адрес панели с учётом переменной окружения; ошибка, если он нигде не задан.
    pub fn panel_url(&self) -> Result<String> {
        let from_env = std::env::var("VRPG_PANEL_URL").ok().filter(|s| !s.trim().is_empty());
        let url = from_env.unwrap_or_else(|| self.panel_url.clone());
        if url.trim().is_empty() {
            anyhow::bail!("не задан адрес панели: переменная VRPG_PANEL_URL или поле panel_url в config.json");
        }
        Ok(url.trim().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_file_gives_defaults() {
        let dir = std::env::temp_dir().join(format!("vrpg-cfg-{}", std::process::id()));
        let c = Config::load_from(&dir.join("nope.json")).unwrap();
        assert_eq!(c, Config::default());
    }

    #[test]
    fn save_and_load_roundtrip() {
        let dir = std::env::temp_dir().join(format!("vrpg-cfg2-{}", std::process::id()));
        let path = dir.join("config.json");
        let c = Config {
            panel_url: "https://p.example".into(),
            launch: LaunchSettings { program: "game".into(), args: vec!["--a".into()] },
        };
        c.save_to(&path).unwrap();
        assert_eq!(Config::load_from(&path).unwrap(), c);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn corrupt_file_is_an_error() {
        let dir = std::env::temp_dir().join(format!("vrpg-cfg3-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        std::fs::write(&path, "{не json").unwrap();
        assert!(Config::load_from(&path).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
