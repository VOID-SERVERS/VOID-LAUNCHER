//! Статус в Discord (Rich Presence) через локальный IPC самого Discord: что сейчас открыто — лаунчер или сборка.
//!
//! Всё живёт в своём потоке: интерфейс только сообщает, что изменилось. Нет Discord — тихо ждём, пока появится.
//! Ничего не уходит в сеть отсюда: данные получает программа Discord на этом же компьютере. Статус пропадает,
//! когда канал закрывается, то есть при выключении настройки или выходе из лаунчера.

use std::io::{self, Read, Write};
use std::sync::OnceLock;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

/// Идентификатор приложения «VOID Servers» в Discord. Не секрет.
const APP_ID: &str = "1461508511686201344";
/// Имя картинки, загруженной в приложении (Rich Presence → Art Assets).
const IMAGE: &str = "logo";
const SITE: &str = "https://servers.encdev.uk";
const INVITE: &str = "https://discord.gg/yKvkK6Crcb";
/// Как часто повторять статус: так замечается перезапуск Discord и находится запущенный позже.
const REFRESH: Duration = Duration::from_secs(15);

const HANDSHAKE: u32 = 0;
const FRAME: u32 = 1;

/// Подписи на языке лаунчера.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Texts {
    pub idle: String,
    pub site: String,
    pub invite: String,
}

#[derive(Debug, Clone, PartialEq)]
struct Game {
    build: String,
    since: u64,
}

#[derive(Debug, Default)]
struct State {
    enabled: bool,
    texts: Texts,
    game: Option<Game>,
}

enum Msg {
    Enabled(bool),
    Texts(Texts),
    Game(Option<Game>),
}

fn send(msg: Msg) {
    static WORKER: OnceLock<Sender<Msg>> = OnceLock::new();
    let tx = WORKER.get_or_init(|| {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || run(rx));
        tx
    });
    let _ = tx.send(msg);
}

pub fn set_enabled(on: bool) {
    send(Msg::Enabled(on));
}

pub fn set_texts(texts: Texts) {
    send(Msg::Texts(texts));
}

/// Показывает в статусе запущенную сборку, пока возвращённое значение живо.
pub fn playing(build: &str) -> Playing {
    let since = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    send(Msg::Game(Some(Game { build: build.to_string(), since })));
    Playing
}

pub struct Playing;

impl Drop for Playing {
    fn drop(&mut self) {
        send(Msg::Game(None));
    }
}

fn run(rx: mpsc::Receiver<Msg>) {
    let mut state = State::default();
    let mut link: Option<Box<dyn Pipe>> = None;
    let mut nonce = 0u64;
    loop {
        match rx.recv_timeout(REFRESH) {
            Ok(Msg::Enabled(on)) => state.enabled = on,
            Ok(Msg::Texts(texts)) => state.texts = texts,
            Ok(Msg::Game(game)) => state.game = game,
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        // подписи приходят из интерфейса: пока их нет, показывать нечего
        if !state.enabled || state.texts.idle.is_empty() {
            link = None;
            continue;
        }
        if link.is_none() {
            link = connect();
        }
        let Some(pipe) = link.as_mut() else { continue };
        nonce += 1;
        if request(pipe, FRAME, &command(&state, nonce)).is_err() {
            link = None;
        }
    }
}

fn command(state: &State, nonce: u64) -> Value {
    let mut activity = json!({
        "assets": { "large_image": IMAGE, "large_text": "VOID Servers" },
        "buttons": [
            { "label": button(&state.texts.site), "url": SITE },
            { "label": button(&state.texts.invite), "url": INVITE },
        ],
    });
    match &state.game {
        Some(game) => {
            activity["details"] = json!(field(&game.build));
            activity["timestamps"] = json!({ "start": game.since });
        }
        None => activity["details"] = json!(field(&state.texts.idle)),
    }
    json!({ "cmd": "SET_ACTIVITY", "args": { "pid": std::process::id(), "activity": activity }, "nonce": nonce.to_string() })
}

/// Discord отвергает весь статус, если строка короче 2 или длиннее 128 знаков.
fn field(text: &str) -> String {
    let mut s: String = text.chars().take(128).collect();
    while s.chars().count() < 2 {
        s.push(' ');
    }
    s
}

/// Подпись кнопки — не длиннее 32 знаков.
fn button(text: &str) -> String {
    field(&text.chars().take(32).collect::<String>())
}

trait Pipe: Read + Write + Send {}
impl<T: Read + Write + Send> Pipe for T {}

fn connect() -> Option<Box<dyn Pipe>> {
    let mut pipe = open()?;
    request(&mut pipe, HANDSHAKE, &json!({ "v": 1, "client_id": APP_ID })).ok()?;
    Some(pipe)
}

#[cfg(windows)]
fn open() -> Option<Box<dyn Pipe>> {
    (0..10).find_map(|n| {
        let file = std::fs::OpenOptions::new().read(true).write(true).open(format!(r"\\.\pipe\discord-ipc-{n}")).ok()?;
        Some(Box::new(file) as Box<dyn Pipe>)
    })
}

#[cfg(unix)]
fn open() -> Option<Box<dyn Pipe>> {
    use std::os::unix::net::UnixStream;
    let base = ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"]
        .iter()
        .find_map(|v| std::env::var_os(v).filter(|d| !d.is_empty()))
        .unwrap_or_else(|| "/tmp".into());
    // Flatpak и Snap прячут сокет Discord в своих подкаталогах
    ["", "app/com.discordapp.Discord", "snap.discord", ".flatpak/dev.vencord.Vesktop/xdg-run"].iter().find_map(|sub| {
        (0..10).find_map(|n| {
            let stream = UnixStream::connect(std::path::Path::new(&base).join(sub).join(format!("discord-ipc-{n}"))).ok()?;
            stream.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
            stream.set_write_timeout(Some(Duration::from_secs(5))).ok()?;
            Some(Box::new(stream) as Box<dyn Pipe>)
        })
    })
}

/// Отправляет кадр и читает ответ: номер операции и длина (по 4 байта, младший вперёд), затем JSON.
fn request(pipe: &mut dyn Pipe, op: u32, body: &Value) -> io::Result<Value> {
    let body = body.to_string();
    let mut frame = Vec::with_capacity(8 + body.len());
    frame.extend_from_slice(&op.to_le_bytes());
    frame.extend_from_slice(&(body.len() as u32).to_le_bytes());
    frame.extend_from_slice(body.as_bytes());
    pipe.write_all(&frame)?;
    let mut head = [0u8; 8];
    pipe.read_exact(&mut head)?;
    let reply_op = u32::from_le_bytes([head[0], head[1], head[2], head[3]]);
    let len = u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize;
    if reply_op != FRAME || len > 64 * 1024 {
        // операция 2 — Discord закрывает канал (например, неизвестное приложение)
        return Err(io::Error::other("Discord закрыл соединение"));
    }
    let mut reply = vec![0; len];
    pipe.read_exact(&mut reply)?;
    Ok(serde_json::from_slice(&reply)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake {
        reply: io::Cursor<Vec<u8>>,
        sent: Vec<u8>,
    }

    impl Read for Fake {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            self.reply.read(buf)
        }
    }

    impl Write for Fake {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.sent.extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn frame(op: u32, body: &str) -> Vec<u8> {
        [&op.to_le_bytes()[..], &(body.len() as u32).to_le_bytes(), body.as_bytes()].concat()
    }

    fn state() -> State {
        State { enabled: true, texts: Texts { idle: "В лаунчере".into(), site: "Сайт проекта".into(), invite: "Наш Discord".into() }, game: None }
    }

    #[test]
    fn frames_are_length_prefixed() {
        let mut pipe = Fake { reply: io::Cursor::new(frame(FRAME, r#"{"evt":"READY"}"#)), sent: Vec::new() };
        let reply = request(&mut pipe, HANDSHAKE, &json!({ "v": 1 })).unwrap();
        assert_eq!(reply["evt"], "READY");
        assert_eq!(pipe.sent, frame(HANDSHAKE, r#"{"v":1}"#));
    }

    #[test]
    fn close_frame_is_an_error() {
        let mut pipe = Fake { reply: io::Cursor::new(frame(2, r#"{"code":4000}"#)), sent: Vec::new() };
        assert!(request(&mut pipe, HANDSHAKE, &json!({})).is_err());
    }

    #[test]
    fn idle_and_game_activity() {
        let mut state = state();
        let idle = command(&state, 1);
        assert_eq!(idle["args"]["activity"]["details"], "В лаунчере");
        assert!(idle["args"]["activity"].get("timestamps").is_none());
        assert_eq!(idle["args"]["activity"]["buttons"][1]["url"], INVITE);
        state.game = Some(Game { build: "V".into(), since: 100 });
        let game = command(&state, 2);
        assert_eq!(game["args"]["activity"]["details"], "V ", "однобуквенное название дополняется до двух знаков");
        assert_eq!(game["args"]["activity"]["timestamps"]["start"], 100);
    }

    /// Живая проверка с запущенным Discord: `cargo test -p vrpg-core live_discord -- --ignored --nocapture`.
    /// Ненадолго ставит статус в профиле этого компьютера.
    #[test]
    #[ignore]
    fn live_discord() {
        let mut pipe = open().expect("Discord не запущен");
        let ready = request(&mut pipe, HANDSHAKE, &json!({ "v": 1, "client_id": APP_ID })).unwrap();
        assert_eq!(ready["evt"], "READY");
        let mut state = state();
        state.game = Some(Game { build: "Проверка статуса".into(), since: SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() });
        let reply = request(&mut pipe, FRAME, &command(&state, 1)).unwrap();
        assert_ne!(reply["evt"], "ERROR", "{reply}");
        println!("{}", reply["data"]);
    }
}
