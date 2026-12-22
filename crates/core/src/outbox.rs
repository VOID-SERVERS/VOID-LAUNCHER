//! Что лаунчер отправил на сервер: локальный журнал, который игрок может посмотреть в настройках.

use crate::config::Config;
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::Path;

const KEEP: usize = 200;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Sent {
    /// Секунды Unix.
    pub at: u64,
    pub kind: String,
    pub detail: String,
}

pub fn record_to(path: &Path, kind: &str, detail: &str) -> std::io::Result<()> {
    let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let mut list = read_from(path);
    list.push(Sent { at, kind: kind.into(), detail: detail.into() });
    let from = list.len().saturating_sub(KEEP);
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p)?;
    }
    let mut f = std::fs::File::create(path)?;
    for s in &list[from..] {
        writeln!(f, "{}", serde_json::to_string(s)?)?;
    }
    Ok(())
}

pub fn read_from(path: &Path) -> Vec<Sent> {
    std::fs::read_to_string(path).unwrap_or_default().lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
}

/// Записывает отправленное; сбой записи не мешает работе лаунчера.
pub fn record(kind: &str, detail: &str) {
    if let Ok(d) = Config::dir() {
        let _ = record_to(&d.join("sent.jsonl"), kind, detail);
    }
}

pub fn read() -> Vec<Sent> {
    Config::dir().map(|d| read_from(&d.join("sent.jsonl"))).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_last_entries() {
        let p = std::env::temp_dir().join(format!("void-outbox-{}.jsonl", std::process::id()));
        let _ = std::fs::remove_file(&p);
        for i in 0..KEEP + 5 {
            record_to(&p, "launch", &i.to_string()).unwrap();
        }
        let l = read_from(&p);
        assert_eq!(l.len(), KEEP);
        assert_eq!(l.last().unwrap().detail, (KEEP + 4).to_string());
        let _ = std::fs::remove_file(p);
    }
}
