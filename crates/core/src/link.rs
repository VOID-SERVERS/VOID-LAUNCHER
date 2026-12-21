//! Привязка лаунчера к аккаунту: локальный адрес возврата (`127.0.0.1:<порт>`) и обмен кода на токен.
//!
//! Порядок: поднять слушатель, открыть в браузере `/link?port=&state=`, дождаться `GET /callback?code=&state=`,
//! проверить `state`, обменять код на токен устройства (см. `api::PanelClient::exchange`).

use anyhow::{Context, Result, bail};
use rand::distr::{Alphanumeric, SampleString};
use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::net::{TcpListener, TcpStream};
use std::time::{Duration, Instant};
use url::Url;

/// Слушатель обратного вызова и случайный `state` (защита от подмены ответа).
pub struct CallbackServer {
    listener: TcpListener,
    pub port: u16,
    pub state: String,
}

impl CallbackServer {
    /// Занимает свободный порт на loopback и генерирует `state`.
    pub fn start() -> Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0").context("не удалось открыть локальный порт")?;
        listener.set_nonblocking(true)?;
        let port = listener.local_addr()?.port();
        let state = Alphanumeric.sample_string(&mut rand::rng(), 32);
        Ok(Self { listener, port, state })
    }

    /// Адрес страницы привязки на сайте.
    pub fn link_url(&self, panel_base: &str) -> String {
        link_url(panel_base, self.port, &self.state)
    }

    /// Ждёт обратный вызов с верным `state` и возвращает код. Посторонние запросы (иконка, чужой state) отклоняются.
    pub fn wait_for_code(&self, timeout: Duration) -> Result<String> {
        self.wait_for_code_cancellable(timeout, &AtomicBool::new(false))
    }

    /// То же, но ожидание можно прервать снаружи (кнопка «Отмена» в интерфейсе).
    pub fn wait_for_code_cancellable(&self, timeout: Duration, cancel: &AtomicBool) -> Result<String> {
        let deadline = Instant::now() + timeout;
        loop {
            if cancel.load(Ordering::Relaxed) {
                bail!("привязка отменена");
            }
            match self.listener.accept() {
                Ok((mut stream, _)) => {
                    if let Some(code) = handle(&mut stream, &self.state) {
                        return Ok(code);
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    if Instant::now() >= deadline {
                        bail!("время ожидания подтверждения на сайте вышло");
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
                Err(e) => return Err(e).context("ошибка локального сервера"),
            }
        }
    }
}

pub fn link_url(panel_base: &str, port: u16, state: &str) -> String {
    format!("{}/link?port={port}&state={state}", panel_base.trim_end_matches('/'))
}

/// Разбирает первую строку HTTP-запроса. Возвращает код, если это верный обратный вызов.
pub fn parse_callback(request_line: &str, expected_state: &str) -> Option<String> {
    let mut parts = request_line.split_whitespace();
    if parts.next()? != "GET" {
        return None;
    }
    let target = parts.next()?;
    let url = Url::parse(&format!("http://127.0.0.1{target}")).ok()?;
    if url.path() != "/callback" {
        return None;
    }
    let mut code = None;
    let mut state = None;
    for (k, v) in url.query_pairs() {
        match k.as_ref() {
            "code" => code = Some(v.into_owned()),
            "state" => state = Some(v.into_owned()),
            _ => {}
        }
    }
    if state.as_deref() != Some(expected_state) {
        return None;
    }
    code.filter(|c| !c.is_empty())
}

fn handle(stream: &mut TcpStream, expected_state: &str) -> Option<String> {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let mut buf = [0u8; 8192];
    let n = stream.read(&mut buf).ok()?;
    let head = String::from_utf8_lossy(&buf[..n]);
    let line = head.lines().next().unwrap_or("");
    let code = parse_callback(line, expected_state);
    let (status, body) = if code.is_some() {
        ("200 OK", "<!doctype html><meta charset=utf-8><title>VOID VRPG</title><p>Готово. Можно закрыть вкладку и вернуться в лаунчер.</p>")
    } else {
        ("404 Not Found", "")
    };
    let resp = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(resp.as_bytes());
    code
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_callback() {
        let line = "GET /callback?code=abc-DEF_123&state=s3cr3t HTTP/1.1";
        assert_eq!(parse_callback(line, "s3cr3t"), Some("abc-DEF_123".into()));
    }

    #[test]
    fn rejects_wrong_state_path_method_or_missing_code() {
        assert_eq!(parse_callback("GET /callback?code=x&state=other HTTP/1.1", "s"), None);
        assert_eq!(parse_callback("GET /callback?code=x HTTP/1.1", "s"), None);
        assert_eq!(parse_callback("GET /favicon.ico HTTP/1.1", "s"), None);
        assert_eq!(parse_callback("POST /callback?code=x&state=s HTTP/1.1", "s"), None);
        assert_eq!(parse_callback("GET /callback?code=&state=s HTTP/1.1", "s"), None);
        assert_eq!(parse_callback("", "s"), None);
    }

    #[test]
    fn builds_link_url() {
        assert_eq!(link_url("https://panel.example/", 5555, "st"), "https://panel.example/link?port=5555&state=st");
    }

    #[test]
    fn server_returns_code_and_ignores_noise() {
        let srv = CallbackServer::start().unwrap();
        assert_eq!(srv.state.len(), 32);
        assert!(srv.port >= 1024);
        let port = srv.port;
        let state = srv.state.clone();
        let t = std::thread::spawn(move || {
            let get = |path: String| {
                let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
                s.write_all(format!("GET {path} HTTP/1.1\r\nHost: x\r\n\r\n").as_bytes()).unwrap();
                let mut out = String::new();
                s.read_to_string(&mut out).unwrap();
                out
            };
            assert!(get("/favicon.ico".into()).starts_with("HTTP/1.1 404"));
            assert!(get("/callback?code=evil&state=wrong".into()).starts_with("HTTP/1.1 404"));
            assert!(get(format!("/callback?code=good&state={state}")).starts_with("HTTP/1.1 200"));
        });
        assert_eq!(srv.wait_for_code(Duration::from_secs(5)).unwrap(), "good");
        t.join().unwrap();
    }

    #[test]
    fn wait_can_be_cancelled() {
        let srv = CallbackServer::start().unwrap();
        let cancel = AtomicBool::new(true);
        let started = Instant::now();
        let err = srv.wait_for_code_cancellable(Duration::from_secs(30), &cancel).unwrap_err();
        assert!(err.to_string().contains("отменена"));
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn times_out_without_callback() {
        let srv = CallbackServer::start().unwrap();
        assert!(srv.wait_for_code(Duration::from_millis(200)).is_err());
    }
}
