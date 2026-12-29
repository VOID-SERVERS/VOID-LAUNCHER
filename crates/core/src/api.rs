//! Клиент API панели (то, что нужно лаунчеру). Сервер: `panel/internal/web/devices.go`.

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde::de::DeserializeOwned;
use std::time::Duration;

/// Ответ обмена кода привязки.
#[derive(Debug, Deserialize, PartialEq)]
pub struct Linked {
    pub token: String,
    #[serde(rename = "deviceId")]
    pub device_id: i64,
    #[serde(rename = "steamId")]
    pub steam_id: String,
}

/// Чьё это устройство.
#[derive(Debug, Deserialize, PartialEq)]
pub struct Me {
    #[serde(rename = "steamId")]
    pub steam_id: String,
    #[serde(rename = "deviceId")]
    pub device_id: i64,
    pub name: String,
}

/// Свежий ключ запуска.
#[derive(Debug, Deserialize, PartialEq)]
pub struct LaunchKey {
    pub key: String,
    #[serde(rename = "steamId")]
    pub steam_id: String,
    #[serde(rename = "expiresIn")]
    pub expires_in: u64,
}

#[derive(Debug, Deserialize, Serialize, Default, Clone, PartialEq)]
pub struct BannedVersion {
    pub id: String,
    #[serde(default)]
    pub project: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub version: String,
}

/// Права на файлы сборки: что игрок может менять, что защищено, какие моды запрещены.
#[derive(Debug, Deserialize, Serialize, Default, Clone, PartialEq)]
pub struct Rules {
    #[serde(default)]
    pub editable: Vec<String>,
    #[serde(default)]
    pub locked: Vec<String>,
    #[serde(default, rename = "bannedMods")]
    pub banned_mods: Vec<String>,
    /// Отдельные запрещённые версии проектов Modrinth.
    #[serde(default, rename = "bannedVersions")]
    pub banned_versions: Vec<BannedVersion>,
    /// Каталоги сверх манифеста, где удаляются лишние файлы (отмечаются в панели).
    #[serde(default)]
    pub managed: Vec<String>,
    /// Запреты на свой контент игрока по типам.
    #[serde(default, rename = "noUserMods")]
    pub no_user_mods: bool,
    #[serde(default, rename = "noUserResourcepacks")]
    pub no_user_resourcepacks: bool,
    #[serde(default, rename = "noUserShaders")]
    pub no_user_shaders: bool,
    /// Разрешены ли моды, которых нет на Modrinth.
    #[serde(default, rename = "allowUnknownMods")]
    pub allow_unknown_mods: bool,
}

impl Rules {
    /// Запрещён ли проект целиком: сравнивается с идентификатором, коротким именем или mod id.
    pub fn bans(&self, name: &str) -> bool {
        !name.is_empty() && self.banned_mods.iter().any(|b| b.eq_ignore_ascii_case(name))
    }

    pub fn bans_version(&self, id: &str) -> bool {
        self.banned_versions.iter().any(|v| v.id == id)
    }

    /// Можно ли игроку добавлять своё этого типа (`mod`, `resourcepack`, `shader`).
    pub fn allows_own(&self, kind: &str) -> bool {
        !match kind {
            "mod" => self.no_user_mods,
            "resourcepack" => self.no_user_resourcepacks,
            "shader" => self.no_user_shaders,
            _ => false,
        }
    }
}

/// Сборка, доступная игроку.
#[derive(Debug, Deserialize, Serialize, Clone, PartialEq)]
pub struct Build {
    pub slug: String,
    pub title: String,
    #[serde(default)]
    pub subtitle: String,
    #[serde(default)]
    pub description: std::collections::HashMap<String, String>,
    #[serde(default, rename = "repoUrl")]
    pub repo_url: String,
    #[serde(default, rename = "ref")]
    pub git_ref: String,
    #[serde(default, rename = "mcVersion")]
    pub mc_version: String,
    #[serde(default)]
    pub loader: String,
    #[serde(default, rename = "loaderVersion")]
    pub loader_version: String,
    #[serde(default, rename = "java")]
    pub java_major: u32,
    #[serde(default)]
    pub main: bool,
    #[serde(default)]
    pub rules: Rules,
    /// Ссылки на картинки, заданные в панели; пустые — не заданы.
    #[serde(default, rename = "avatarUrl")]
    pub avatar_url: String,
    #[serde(default, rename = "bannerUrl")]
    pub banner_url: String,
    /// Названия серверов проекта, относящихся к этой сборке.
    #[serde(default)]
    pub servers: Vec<String>,
}

/// Новость проекта.
#[derive(Debug, Deserialize, Serialize, Clone, PartialEq)]
pub struct NewsItem {
    pub id: i64,
    #[serde(default)]
    pub title: std::collections::HashMap<String, String>,
    #[serde(default)]
    pub body: std::collections::HashMap<String, String>,
    #[serde(default, rename = "imageUrl")]
    pub image_url: String,
    #[serde(default, rename = "linkUrl")]
    pub link_url: String,
    #[serde(default, rename = "publishedAt")]
    pub published_at: String,
}

/// Текст на нужном языке; если перевода нет, берётся русский.
pub fn localized<'a>(m: &'a std::collections::HashMap<String, String>, lang: &str) -> &'a str {
    m.get(lang).filter(|s| !s.is_empty()).or_else(|| m.get("ru")).map(String::as_str).unwrap_or("")
}

#[derive(Debug, Deserialize)]
struct BuildList {
    builds: Vec<Build>,
}

#[derive(Debug, Deserialize)]
struct NewsList {
    news: Vec<NewsItem>,
}

#[derive(Debug, Deserialize)]
struct ErrBody {
    error: String,
}

/// Ошибка, которую вернула панель; код нужен лаунчеру, чтобы отличить «отвязано» от «сеть недоступна».
#[derive(Debug)]
pub struct PanelError {
    pub status: u16,
    pub message: String,
}

impl std::fmt::Display for PanelError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} (код {})", self.message, self.status)
    }
}

impl std::error::Error for PanelError {}

pub struct PanelClient {
    base: String,
    http: reqwest::blocking::Client,
}

impl PanelClient {
    pub fn new(base_url: &str) -> Result<Self> {
        let http = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(15))
            .user_agent(concat!("vrpg-launcher/", env!("CARGO_PKG_VERSION")))
            .build()
            .context("не удалось создать HTTP-клиент")?;
        Ok(Self { base: base_url.trim_end_matches('/').to_string(), http })
    }

    pub fn base(&self) -> &str {
        &self.base
    }

    /// Меняет одноразовый код привязки на токен устройства.
    pub fn exchange(&self, code: &str, device_name: &str) -> Result<Linked> {
        let r = self
            .http
            .post(format!("{}/api/launcher/link/exchange", self.base))
            .json(&serde_json::json!({ "code": code, "name": device_name }))
            .send()
            .context("панель недоступна")?;
        parse(r)
    }

    pub fn me(&self, token: &str) -> Result<Me> {
        let r = self
            .http
            .get(format!("{}/api/launcher/me", self.base))
            .bearer_auth(token)
            .send()
            .context("панель недоступна")?;
        parse(r)
    }

    /// Сообщение режима обслуживания; пустая строка — проект работает как обычно.
    pub fn maintenance(&self) -> Result<String> {
        let v: serde_json::Value = parse(self.http.get(format!("{}/api/public/status", self.base)).send().context("панель недоступна")?)?;
        Ok(v["maintenance"].as_str().unwrap_or_default().to_string())
    }

    pub fn builds(&self, token: &str) -> Result<Vec<Build>> {
        let r = self
            .http
            .get(format!("{}/api/launcher/builds", self.base))
            .bearer_auth(token)
            .send()
            .context("панель недоступна")?;
        Ok(parse::<BuildList>(r)?.builds)
    }

    pub fn news(&self, token: &str, limit: u32) -> Result<Vec<NewsItem>> {
        let r = self
            .http
            .get(format!("{}/api/launcher/news?limit={limit}", self.base))
            .bearer_auth(token)
            .send()
            .context("панель недоступна")?;
        Ok(parse::<NewsList>(r)?.news)
    }

    /// Записывает событие лаунчера в журнал панели (запуск, остановка защитой). Ошибки не критичны: вызывающий их игнорирует.
    pub fn event(&self, token: &str, kind: &str, detail: &str) -> Result<()> {
        let r = self
            .http
            .post(format!("{}/api/launcher/events", self.base))
            .bearer_auth(token)
            .json(&serde_json::json!({ "kind": kind, "detail": detail }))
            .send()
            .context("панель недоступна")?;
        let _: serde_json::Value = parse(r)?;
        Ok(())
    }

    /// Отзывает токен этого устройства на панели. Панель без такого адреса отвечает 404 — это не ошибка.
    pub fn unlink(&self, token: &str) -> Result<()> {
        let r = self.http.post(format!("{}/api/launcher/unlink", self.base)).bearer_auth(token).send().context("панель недоступна")?;
        if r.status().as_u16() == 404 {
            return Ok(());
        }
        let _: serde_json::Value = parse(r)?;
        Ok(())
    }

    /// Отчёт игрока об ошибке (текст и хвост журнала).
    pub fn report(&self, token: &str, text: &str, log: &str) -> Result<()> {
        let r = self
            .http
            .post(format!("{}/api/launcher/report", self.base))
            .bearer_auth(token)
            .json(&serde_json::json!({ "text": text, "log": log, "version": env!("CARGO_PKG_VERSION") }))
            .send()
            .context("панель недоступна")?;
        if r.status().as_u16() == 404 {
            bail!("сервер пока не принимает отчёты. Скопируйте сведения и отправьте их администрации");
        }
        let _: serde_json::Value = parse(r)?;
        Ok(())
    }

    /// Ссылка на Discord из публичного конфига панели (`links.discord`), если задана и это https.
    pub fn discord_url(&self) -> Result<Option<String>> {
        let v: serde_json::Value = parse(self.http.get(format!("{}/api/launcher/config", self.base)).send().context("панель недоступна")?)?;
        Ok(v["links"]["discord"].as_str().filter(|s| s.starts_with("https://")).map(str::to_string))
    }

    pub fn launch_key(&self, token: &str) -> Result<LaunchKey> {
        let r = self
            .http
            .post(format!("{}/api/launcher/launch-key", self.base))
            .bearer_auth(token)
            .send()
            .context("панель недоступна")?;
        parse(r)
    }
}

fn parse<T: DeserializeOwned>(r: reqwest::blocking::Response) -> Result<T> {
    let status = r.status();
    if status.is_success() {
        return r.json::<T>().context("некорректный ответ панели");
    }
    let text = r.text().unwrap_or_default();
    let message = serde_json::from_str::<ErrBody>(&text).map(|e| e.error).unwrap_or_else(|_| format!("HTTP {status}"));
    bail!(PanelError { status: status.as_u16(), message })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    /// Минимальный фальшивый сервер: на каждый запрос отвечает по заранее заданному списку (статус, тело).
    fn fake_server(replies: Vec<(u16, &'static str)>) -> (String, std::thread::JoinHandle<Vec<String>>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        let h = std::thread::spawn(move || {
            let mut seen = Vec::new();
            for (status, body) in replies {
                let (mut s, _) = l.accept().unwrap();
                let mut buf = [0u8; 4096];
                let n = s.read(&mut buf).unwrap();
                seen.push(String::from_utf8_lossy(&buf[..n]).to_string());
                let resp = format!(
                    "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                s.write_all(resp.as_bytes()).unwrap();
            }
            seen
        });
        (url, h)
    }

    #[test]
    fn exchange_me_and_key() {
        let (url, h) = fake_server(vec![
            (200, r#"{"token":"vrpgd_abc","deviceId":3,"steamId":"76561198855120185"}"#),
            (200, r#"{"steamId":"76561198855120185","deviceId":3,"name":"ПК"}"#),
            (200, r#"{"key":"k","steamId":"76561198855120185","expiresIn":21600}"#),
        ]);
        let c = PanelClient::new(&url).unwrap();
        let linked = c.exchange("code-code-code-code-code", "ПК").unwrap();
        assert_eq!(linked.token, "vrpgd_abc");
        assert_eq!(linked.device_id, 3);
        assert_eq!(c.me("vrpgd_abc").unwrap().name, "ПК");
        let key = c.launch_key("vrpgd_abc").unwrap();
        assert_eq!((key.key.as_str(), key.expires_in), ("k", 21600));

        let seen = h.join().unwrap();
        assert!(seen[0].starts_with("POST /api/launcher/link/exchange"));
        assert!(seen[1].starts_with("GET /api/launcher/me"));
        assert!(seen[1].to_lowercase().contains("authorization: bearer vrpgd_abc"));
        assert!(seen[2].starts_with("POST /api/launcher/launch-key"));
    }

    #[test]
    fn builds_and_news_parse() {
        let (url, h) = fake_server(vec![
            (200, r#"{"builds":[{"servers":["Мир 1"],"slug":"void-vrpg","title":"Void VRPG","subtitle":"Void VanillaRPG","description":{"ru":"р","en":""},"mcVersion":"26.4.1","loader":"neoforge","java":25,"main":true,"rules":{"editable":["options.txt"],"locked":[],"bannedMods":["xray"]}}]}"#),
            (200, r#"{"news":[{"id":1,"title":{"ru":"Привет","en":""},"body":{"ru":"т"},"imageUrl":"","linkUrl":"","publishedAt":"2026-12-01T00:00:00Z"}]}"#),
        ]);
        let c = PanelClient::new(&url).unwrap();
        let b = c.builds("t").unwrap();
        assert_eq!((b[0].slug.as_str(), b[0].java_major, b[0].main), ("void-vrpg", 25, true));
        assert_eq!(b[0].rules.banned_mods, vec!["xray"]);
        assert_eq!(b[0].servers, vec!["Мир 1"]);
        let n = c.news("t", 5).unwrap();
        assert_eq!(localized(&n[0].title, "en"), "Привет");
        assert_eq!(localized(&b[0].description, "en"), "р");
        let seen = h.join().unwrap();
        assert!(seen[1].starts_with("GET /api/launcher/news?limit=5"));
    }

    #[test]
    fn panel_error_keeps_status_and_message() {
        let (url, h) = fake_server(vec![(401, r#"{"error":"устройство отвязано или токен неверен"}"#)]);
        let err = PanelClient::new(&url).unwrap().me("vrpgd_x").unwrap_err();
        let pe = err.downcast_ref::<PanelError>().expect("PanelError");
        assert_eq!(pe.status, 401);
        assert!(pe.message.contains("отвязано"));
        h.join().unwrap();
    }

    #[test]
    fn unreachable_panel_is_not_a_panel_error() {
        let err = PanelClient::new("http://127.0.0.1:1").unwrap().me("t").unwrap_err();
        assert!(err.downcast_ref::<PanelError>().is_none());
    }
}
