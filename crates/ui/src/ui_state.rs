//! Состояние интерфейса для QML: тема, акцент, палитра, положение окна. Хранится в `config.json` (раздел `ui`).

use crate::palette::{self, palette};
use vrpg_core::config::{Config, UiSettings};

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qml_singleton]
        #[qproperty(bool, dark)]
        #[qproperty(QString, accent)]
        #[qproperty(QString, bg)]
        #[qproperty(QString, panel)]
        #[qproperty(QString, panel2)]
        #[qproperty(QString, line)]
        #[qproperty(QString, text)]
        #[qproperty(QString, muted)]
        #[qproperty(QString, sel)]
        #[qproperty(QString, accent2)]
        #[qproperty(QString, accent_light, cxx_name = "accentLight")]
        #[qproperty(i32, win_x, cxx_name = "winX")]
        #[qproperty(i32, win_y, cxx_name = "winY")]
        #[qproperty(i32, win_w, cxx_name = "winW")]
        #[qproperty(i32, win_h, cxx_name = "winH")]
        #[qproperty(bool, win_max, cxx_name = "winMax")]
        #[qproperty(bool, side_collapsed, cxx_name = "sideCollapsed")]
        #[qproperty(bool, hide_incompatible, cxx_name = "hideIncompatible")]
        #[qproperty(QString, after_launch, cxx_name = "afterLaunch")]
        #[qproperty(QString, lang)]
        #[qproperty(bool, privacy_accepted, cxx_name = "privacyAccepted")]
        #[qproperty(QString, pinned_json, cxx_name = "pinnedJson")]
        #[qproperty(QString, hidden_json, cxx_name = "hiddenJson")]
        #[qproperty(QString, version)]
        #[qproperty(QString, steam_id, cxx_name = "steamId")]
        type Ui = super::UiRust;

        #[qinvokable]
        #[cxx_name = "applyDark"]
        fn apply_dark(self: Pin<&mut Ui>, dark: bool);

        #[qinvokable]
        #[cxx_name = "applyAccent"]
        fn apply_accent(self: Pin<&mut Ui>, color: &QString);

        #[qinvokable]
        #[cxx_name = "saveWindow"]
        fn save_window(self: Pin<&mut Ui>, x: i32, y: i32, w: i32, h: i32, maximized: bool);

        #[qinvokable]
        #[cxx_name = "applyPrefs"]
        fn apply_prefs(self: Pin<&mut Ui>, hide_incompatible: bool, after_launch: &QString, lang: &QString);

        #[qinvokable]
        #[cxx_name = "togglePinned"]
        fn toggle_pinned(self: Pin<&mut Ui>, slug: &QString);

        #[qinvokable]
        #[cxx_name = "toggleHidden"]
        fn toggle_hidden(self: Pin<&mut Ui>, slug: &QString);

        #[qinvokable]
        #[cxx_name = "acceptPrivacy"]
        fn accept_privacy(self: Pin<&mut Ui>);

        #[qinvokable]
        #[cxx_name = "applyCollapsed"]
        fn apply_collapsed(self: Pin<&mut Ui>, collapsed: bool);
    }

    impl cxx_qt::Initialize for Ui {}
}

use core::pin::Pin;
use cxx_qt::Initialize;
use cxx_qt_lib::QString;

pub struct UiRust {
    dark: bool,
    accent: QString,
    bg: QString,
    panel: QString,
    panel2: QString,
    line: QString,
    text: QString,
    muted: QString,
    sel: QString,
    accent2: QString,
    accent_light: QString,
    win_x: i32,
    win_y: i32,
    win_w: i32,
    win_h: i32,
    win_max: bool,
    side_collapsed: bool,
    hide_incompatible: bool,
    after_launch: QString,
    lang: QString,
    privacy_accepted: bool,
    pinned_json: QString,
    hidden_json: QString,
    version: QString,
    steam_id: QString,
}

impl Default for UiRust {
    fn default() -> Self {
        let q = || QString::from("");
        Self {
            dark: true,
            accent: q(),
            bg: q(),
            panel: q(),
            panel2: q(),
            line: q(),
            text: q(),
            muted: q(),
            sel: q(),
            accent2: q(),
            accent_light: q(),
            win_x: 0,
            win_y: 0,
            win_w: 0,
            win_h: 0,
            win_max: false,
            side_collapsed: false,
            hide_incompatible: false,
            after_launch: QString::from("window"),
            lang: QString::from("auto"),
            privacy_accepted: true,
            pinned_json: QString::from("[]"),
            hidden_json: QString::from("[]"),
            version: QString::from(env!("CARGO_PKG_VERSION")),
            steam_id: q(),
        }
    }
}

/// Читает конфиг, меняет раздел `ui` и сохраняет. Ошибки записи не должны ронять интерфейс.
fn update_settings(f: impl FnOnce(&mut UiSettings)) {
    let mut cfg = Config::load().unwrap_or_default();
    f(&mut cfg.ui);
    if let Ok(path) = Config::path() {
        if let Err(e) = cfg.save_to(&path) {
            eprintln!("не удалось сохранить настройки: {e:#}");
        }
    }
}

impl qobject::Ui {
    fn show_palette(mut self: Pin<&mut Self>, dark: bool, accent: &str) {
        let p = palette(dark, accent);
        self.as_mut().set_dark(dark);
        self.as_mut().set_accent(QString::from(p.accent.as_str()));
        self.as_mut().set_bg(QString::from(p.bg.as_str()));
        self.as_mut().set_panel(QString::from(p.panel.as_str()));
        self.as_mut().set_panel2(QString::from(p.panel2.as_str()));
        self.as_mut().set_line(QString::from(p.line.as_str()));
        self.as_mut().set_text(QString::from(p.text.as_str()));
        self.as_mut().set_muted(QString::from(p.muted.as_str()));
        self.as_mut().set_sel(QString::from(p.sel.as_str()));
        self.as_mut().set_accent2(QString::from(p.accent2.as_str()));
        self.as_mut().set_accent_light(QString::from(p.accent_light.as_str()));
    }

    pub fn apply_dark(self: Pin<&mut Self>, dark: bool) {
        let accent = String::from(self.accent());
        self.show_palette(dark, &accent);
        update_settings(|u| u.theme = if dark { "dark".into() } else { "light".into() });
    }

    pub fn apply_accent(self: Pin<&mut Self>, color: &QString) {
        let accent = palette::normalize_accent(&String::from(color));
        let dark = *self.dark();
        self.show_palette(dark, &accent);
        update_settings(|u| u.accent = accent);
    }

    pub fn save_window(mut self: Pin<&mut Self>, x: i32, y: i32, w: i32, h: i32, maximized: bool) {
        // Размер и позицию запоминаем только для обычного окна: развёрнутое окно хранит прежние значения.
        if !maximized {
            self.as_mut().set_win_x(x);
            self.as_mut().set_win_y(y);
            self.as_mut().set_win_w(w);
            self.as_mut().set_win_h(h);
        }
        self.as_mut().set_win_max(maximized);
        let (px, py, pw, ph) = (*self.win_x(), *self.win_y(), *self.win_w(), *self.win_h());
        update_settings(|u| {
            u.window.x = px;
            u.window.y = py;
            u.window.width = pw;
            u.window.height = ph;
            u.window.maximized = maximized;
        });
    }

    pub fn apply_prefs(mut self: Pin<&mut Self>, hide_incompatible: bool, after_launch: &QString, lang: &QString) {
        let (after, lang) = (after_launch.to_string(), lang.to_string());
        let after = if ["window", "stay", "tray"].contains(&after.as_str()) { after } else { "window".into() };
        let lang = if ["auto", "ru", "en"].contains(&lang.as_str()) { lang } else { "auto".into() };
        self.as_mut().set_hide_incompatible(hide_incompatible);
        self.as_mut().set_after_launch(QString::from(after.as_str()));
        self.as_mut().set_lang(QString::from(lang.as_str()));
        crate::i18n::set_language(&lang);
        update_settings(|u| {
            u.hide_incompatible = hide_incompatible;
            u.after_launch = after;
            u.lang = lang;
        });
    }

    pub fn toggle_pinned(mut self: Pin<&mut Self>, slug: &QString) {
        let slug = slug.to_string();
        let mut list = toggled(&self.pinned_json().to_string(), &slug);
        // Скрытую сборку закреплять нельзя
        list.retain(|s| s != &slug || !from_json(&self.hidden_json().to_string()).contains(&slug));
        self.as_mut().set_pinned_json(QString::from(to_json(&list).as_str()));
        update_settings(|u| u.pinned = list);
    }

    pub fn toggle_hidden(mut self: Pin<&mut Self>, slug: &QString) {
        let slug = slug.to_string();
        let hidden = toggled(&self.hidden_json().to_string(), &slug);
        let mut pinned = from_json(&self.pinned_json().to_string());
        pinned.retain(|s| s != &slug);
        self.as_mut().set_hidden_json(QString::from(to_json(&hidden).as_str()));
        self.as_mut().set_pinned_json(QString::from(to_json(&pinned).as_str()));
        update_settings(|u| {
            u.hidden = hidden;
            u.pinned = pinned;
        });
    }

    pub fn accept_privacy(mut self: Pin<&mut Self>) {
        self.as_mut().set_privacy_accepted(true);
        update_settings(|u| u.privacy_accepted = true);
    }

    pub fn apply_collapsed(mut self: Pin<&mut Self>, collapsed: bool) {
        self.as_mut().set_side_collapsed(collapsed);
        update_settings(|u| u.sidebar_collapsed = collapsed);
    }
}

impl Initialize for qobject::Ui {
    fn initialize(mut self: Pin<&mut Self>) {
        let cfg = Config::load().unwrap_or_default();
        let dark = cfg.ui.theme != "light";
        let accent = palette::normalize_accent(&cfg.ui.accent);
        self.as_mut().show_palette(dark, &accent);
        self.as_mut().set_win_x(cfg.ui.window.x);
        self.as_mut().set_win_y(cfg.ui.window.y);
        self.as_mut().set_win_w(cfg.ui.window.width);
        self.as_mut().set_win_h(cfg.ui.window.height);
        self.as_mut().set_win_max(cfg.ui.window.maximized);
        self.as_mut().set_side_collapsed(cfg.ui.sidebar_collapsed);
        self.as_mut().set_hide_incompatible(cfg.ui.hide_incompatible);
        self.as_mut().set_after_launch(QString::from(cfg.ui.after_launch.as_str()));
        self.as_mut().set_lang(QString::from(cfg.ui.lang.as_str()));
        self.as_mut().set_privacy_accepted(cfg.ui.privacy_accepted);
        self.as_mut().set_pinned_json(QString::from(to_json(&cfg.ui.pinned).as_str()));
        self.as_mut().set_hidden_json(QString::from(to_json(&cfg.ui.hidden).as_str()));
        let id = vrpg_core::steam::active_steam_id().map(|v| v.to_string()).unwrap_or_default();
        self.as_mut().set_steam_id(QString::from(id.as_str()));
    }
}

fn from_json(s: &str) -> Vec<String> {
    serde_json::from_str(s).unwrap_or_default()
}

fn to_json(v: &[String]) -> String {
    serde_json::to_string(v).unwrap_or_else(|_| "[]".into())
}

/// Добавляет элемент в список, а если он уже есть — убирает.
fn toggled(json: &str, slug: &str) -> Vec<String> {
    let mut v = from_json(json);
    if let Some(i) = v.iter().position(|s| s == slug) {
        v.remove(i);
    } else {
        v.push(slug.to_string());
    }
    v
}

#[cfg(test)]
mod list_tests {
    use super::*;

    #[test]
    fn toggled_adds_then_removes() {
        let a = toggled("[]", "x");
        assert_eq!(a, vec!["x"]);
        assert!(toggled(&to_json(&a), "x").is_empty());
    }
}
