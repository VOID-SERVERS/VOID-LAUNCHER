//! Хранение токена устройства. В продакшене токен лежит в хранилище ОС (Windows Credential Manager,
//! Linux Secret Service), а не в файле конфигурации.

use anyhow::{Context, Result};
use std::sync::Mutex;

pub trait TokenStore {
    fn load(&self) -> Result<Option<String>>;
    fn save(&self, token: &str) -> Result<()>;
    fn clear(&self) -> Result<()>;
}

/// Хранилище ОС.
pub struct OsTokenStore {
    entry: keyring::Entry,
}

impl OsTokenStore {
    pub fn new() -> Result<Self> {
        let entry = keyring::Entry::new("vrpg-launcher", "device-token").context("хранилище ОС недоступно")?;
        Ok(Self { entry })
    }
}

impl TokenStore for OsTokenStore {
    fn load(&self) -> Result<Option<String>> {
        match self.entry.get_password() {
            Ok(t) => Ok(Some(t)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(e).context("не удалось прочитать токен из хранилища ОС"),
        }
    }

    fn save(&self, token: &str) -> Result<()> {
        self.entry.set_password(token).context("не удалось сохранить токен в хранилище ОС")
    }

    fn clear(&self) -> Result<()> {
        match self.entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e).context("не удалось удалить токен из хранилища ОС"),
        }
    }
}

/// Хранилище в памяти (тесты).
#[derive(Default)]
pub struct MemoryTokenStore(Mutex<Option<String>>);

impl TokenStore for MemoryTokenStore {
    fn load(&self) -> Result<Option<String>> {
        Ok(self.0.lock().unwrap().clone())
    }
    fn save(&self, token: &str) -> Result<()> {
        *self.0.lock().unwrap() = Some(token.to_string());
        Ok(())
    }
    fn clear(&self) -> Result<()> {
        *self.0.lock().unwrap() = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_store_roundtrip() {
        let s = MemoryTokenStore::default();
        assert_eq!(s.load().unwrap(), None);
        s.save("t").unwrap();
        assert_eq!(s.load().unwrap(), Some("t".into()));
        s.clear().unwrap();
        assert_eq!(s.load().unwrap(), None);
    }
}
