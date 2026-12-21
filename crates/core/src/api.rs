//! Клиент API панели (то, что нужно лаунчеру). Сервер: `panel/internal/web/devices.go`.

use anyhow::{Context, Result, bail};
use serde::Deserialize;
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
