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

/// Положение и размер окна (физические пиксели). Нулевая ширина значит «не сохранено».
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct WindowState {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub maximized: bool,
}

/// Оформление и состояние интерфейса: тема и акцентный цвет настраиваются, остальное запоминается само.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct UiSettings {
    /// `dark` или `light`.
    pub theme: String,
    /// Акцентный цвет в виде `#rrggbb`.
    pub accent: String,
    pub window: WindowState,
    pub sidebar_collapsed: bool,
    /// Скрывать в поиске контента то, что не подходит сборке (иначе такое показывается серым).
    #[serde(default)]
    pub hide_incompatible: bool,
    /// Свой ник в игре; пусто — берётся из Steam, если подходит.
    #[serde(default)]
    pub nick: String,
    /// Что делать лаунчеру после запуска игры: `window` (только окно журнала), `stay` или `tray`.
    #[serde(default = "default_after")]
    pub after_launch: String,
    /// Язык интерфейса: `auto`, `ru` или `en`.
    #[serde(default = "default_lang")]
    pub lang: String,
    /// Игрок принял политику конфиденциальности (показывается один раз при первом запуске).
    #[serde(default)]
    pub privacy_accepted: bool,
    /// Канал обновлений лаунчера: `stable` или `beta`.
    #[serde(default = "default_channel")]
    pub channel: String,
    /// Закреплённые сборки (показываются первыми).
    #[serde(default)]
    pub pinned: Vec<String>,
    /// Скрытые сборки (их можно вернуть в настройках).
    #[serde(default)]
    pub hidden: Vec<String>,
    /// Ручной порядок сборок в боковом меню (slug по порядку).
    #[serde(default)]
    pub order: Vec<String>,
    /// Сборка, которую запускали последней (её показывает «Главная»).
    #[serde(default)]
    pub last_build: String,
    /// Уведомления Windows (игра закрыта, обновление лаунчера).
    #[serde(default = "default_true")]
    pub notifications: bool,
    /// Системные звуки Windows при завершении загрузки, ошибке и закрытии игры.
    #[serde(default = "default_true")]
    pub sounds: bool,
    /// Статус в Discord: лаунчер или сборка и время игры.
    #[serde(default = "default_true")]
    pub discord: bool,
    /// Настройки игры, общие для всех сборок.
    #[serde(default)]
    pub game: GameDefaults,
    /// Размер окна «Установить контент»; 0 — по умолчанию.
    #[serde(default)]
    pub content_w: i32,
    #[serde(default)]
    pub content_h: i32,
}

fn default_true() -> bool {
    true
}

/// Память, аргументы JVM и окно игры.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct GameDefaults {
    #[serde(default)]
    pub memory_mb: u32,
    #[serde(default)]
    pub jvm_args: String,
    /// Размер окна игры; 0 — как решит игра.
    #[serde(default)]
    pub width: u32,
    #[serde(default)]
    pub height: u32,
    #[serde(default)]
    pub fullscreen: bool,
}

fn default_channel() -> String {
    "stable".into()
}

fn default_after() -> String {
    "window".into()
}

fn default_lang() -> String {
    "auto".into()
}

impl Default for UiSettings {
    fn default() -> Self {
        Self { theme: "dark".into(), accent: "#e6e6e6".into(), window: WindowState::default(), sidebar_collapsed: false, hide_incompatible: false, nick: String::new(), after_launch: default_after(), lang: default_lang(), privacy_accepted: false, channel: default_channel(), pinned: vec![], hidden: vec![], order: vec![], last_build: String::new(), notifications: true, sounds: true, discord: true, game: GameDefaults::default(), content_w: 0, content_h: 0 }
    }
}

/// Настройки одной сборки (общие для всех сборок значения лежат в `UiSettings`).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct BuildSettings {
    /// Каталог игры; пусто — каталог лаунчера по умолчанию.
    #[serde(default)]
    pub dir: String,
    /// Память для Java в мегабайтах; 0 — выбрать автоматически.
    #[serde(default)]
    pub memory_mb: u32,
    /// Дополнительные аргументы JVM одной строкой.
    #[serde(default)]
    pub jvm_args: String,
    /// Запуск без пользовательских модов.
    #[serde(default)]
    pub safe_mode: bool,
    /// «Персональные настройки сборки»; `None` — старый конфиг: персональные, если что-то уже задано.
    #[serde(default)]
    pub own: Option<bool>,
    #[serde(default)]
    pub width: u32,
    #[serde(default)]
    pub height: u32,
    #[serde(default)]
    pub fullscreen: bool,
}

impl BuildSettings {
    pub fn is_own(&self) -> bool {
        self.own.unwrap_or(self.memory_mb > 0 || !self.jvm_args.is_empty())
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Config {
    #[serde(default)]
    pub builds: std::collections::HashMap<String, BuildSettings>,
    /// Адрес панели, например `https://panel.example`. Переменная окружения `VOID_PANEL_URL` его переопределяет.
    #[serde(default)]
    pub panel_url: String,
    #[serde(default)]
    pub launch: LaunchSettings,
    #[serde(default)]
    pub ui: UiSettings,
}

impl Config {
    /// Настройки, с которыми запускается сборка: свои (если включены) или общие.
    pub fn effective(&self, slug: &str) -> BuildSettings {
        let mut s = self.builds.get(slug).cloned().unwrap_or_default();
        if !s.is_own() {
            let g = &self.ui.game;
            (s.memory_mb, s.jvm_args, s.width, s.height, s.fullscreen) = (g.memory_mb, g.jvm_args.clone(), g.width, g.height, g.fullscreen);
        }
        s
    }

    /// Каталог данных лаунчера: `%APPDATA%\vrpg-launcher` (Windows), `~/.local/share/vrpg-launcher` (Linux).
    /// Переносимый режим: файл `portable.flag` рядом с программой — всё лежит в `data` рядом с ней.
    pub fn dir() -> Result<PathBuf> {
        if let Some(d) = std::env::current_exe().ok().and_then(|e| e.parent().and_then(portable_dir)) {
            return Ok(d);
        }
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

    /// Каталог игры для сборки: заданный пользователем или каталог лаунчера по умолчанию.
    pub fn build_dir(&self, slug: &str) -> Result<PathBuf> {
        match self.builds.get(slug).map(|b| b.dir.trim()).filter(|d| !d.is_empty()) {
            Some(d) => Ok(absolute_dir(d, cfg!(unix).then_some(Path::new("/")), &dirs::home_dir().context("не найден домашний каталог")?)),
            None => Ok(Self::dir()?.join("instances").join(slug)),
        }
    }

    /// Адрес панели с учётом переменной окружения; ошибка, если он нигде не задан.
    pub fn panel_url(&self) -> Result<String> {
        let from_env = std::env::var("VOID_PANEL_URL").ok().filter(|s| !s.trim().is_empty());
        let configured = Some(self.panel_url.clone()).filter(|s| !s.trim().is_empty());
        // Адрес по умолчанию вшивается при сборке релиза: VOID_DEFAULT_PANEL_URL=... cargo build --release
        let built_in = option_env!("VOID_DEFAULT_PANEL_URL").map(str::to_string).filter(|s| !s.trim().is_empty());
        let url = from_env.or(configured).or(built_in).unwrap_or_default();
        if url.trim().is_empty() {
            anyhow::bail!("не задан адрес панели: переменная VOID_PANEL_URL или поле panel_url в config.json");
        }
        Ok(url.trim().to_string())
    }
}

/// Каталог данных переносимого режима для программы из `exe_dir`.
fn portable_dir(exe_dir: &Path) -> Option<PathBuf> {
    exe_dir.join("portable.flag").is_file().then(|| exe_dir.join("data"))
}

/// Папка игры из поля ввода или из окна выбора: окно отдаёт адрес `file://…`.
pub fn dir_from_input(text: &str) -> String {
    let text = text.trim();
    let from_url = text.starts_with("file:").then(|| url::Url::parse(text).ok()?.to_file_path().ok()).flatten();
    from_url.map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|| text.to_string())
}

/// Делает путь к папке игры абсолютным: игра запускается из неё же, и относительный путь удвоился бы.
/// Версии до 0.1.7 на Linux сохраняли выбранную папку без начального `/`.
fn absolute_dir(dir: &str, top: Option<&Path>, home: &Path) -> PathBuf {
    let path = Path::new(dir);
    if path.is_absolute() {
        return path.to_path_buf();
    }
    match (top, path.components().next()) {
        (Some(top), Some(first)) if top.join(first).is_dir() => top.join(path),
        _ => home.join(path),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn portable_flag_moves_data_next_to_exe() {
        let d = std::env::temp_dir().join(format!("void-portable-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        assert_eq!(portable_dir(&d), None);
        std::fs::write(d.join("portable.flag"), "").unwrap();
        assert_eq!(portable_dir(&d), Some(d.join("data")));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn effective_settings_prefer_own() {
        let mut c = Config::default();
        c.ui.game.memory_mb = 6000;
        assert_eq!(c.effective("a").memory_mb, 6000);
        c.builds.insert("a".into(), BuildSettings { memory_mb: 2000, ..Default::default() });
        assert_eq!(c.effective("a").memory_mb, 2000, "старые настройки сборки остаются своими");
        c.builds.get_mut("a").unwrap().own = Some(false);
        assert_eq!(c.effective("a").memory_mb, 6000);
    }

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
            ui: UiSettings { theme: "light".into(), accent: "#4fd1c5".into(), ..UiSettings::default() },
            ..Default::default()
        };
        c.save_to(&path).unwrap();
        assert_eq!(Config::load_from(&path).unwrap(), c);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn old_config_without_ui_section_still_loads() {
        let dir = std::env::temp_dir().join(format!("vrpg-cfg4-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        std::fs::write(&path, r#"{"panel_url":"https://p.example"}"#).unwrap();
        let c = Config::load_from(&path).unwrap();
        assert_eq!(c.ui, UiSettings::default());
        assert_eq!(c.ui.theme, "dark");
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

    #[test]
    fn game_dir_is_always_absolute() {
        let base = std::env::temp_dir().join(format!("vrpg-dir-{}", std::process::id()));
        let (top, home) = (base.join("top"), base.join("home"));
        std::fs::create_dir_all(top.join("mnt")).unwrap();
        // путь, потерявший начальный слеш
        assert_eq!(absolute_dir("mnt/HDD/game", Some(&top), &home), top.join("mnt/HDD/game"));
        assert_eq!(absolute_dir("games/void", Some(&top), &home), home.join("games/void"));
        assert_eq!(absolute_dir("mnt/game", None, &home), home.join("mnt/game"));
        let full = base.join("full");
        assert_eq!(absolute_dir(&full.to_string_lossy(), Some(&top), &home), full);
    }

    #[test]
    fn folder_dialog_url_becomes_a_path() {
        let dir = std::env::temp_dir().join("void папка игры");
        let url = url::Url::from_file_path(&dir).unwrap();
        assert_eq!(dir_from_input(url.as_str()), dir.to_string_lossy());
        assert_eq!(dir_from_input("  /mnt/HDD/game "), "/mnt/HDD/game");
    }
}
