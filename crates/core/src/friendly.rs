//! Ошибки простым языком: техническая причина уходит в журнал, игроку показывается понятная фраза.

use anyhow::Error;

/// Понятное объяснение для известных классов ошибок; для остальных — исходный текст цепочки.
pub fn message(e: &Error) -> String {
    for cause in e.chain() {
        if let Some(r) = cause.downcast_ref::<reqwest::Error>() {
            if r.is_timeout() {
                return "Сервер не ответил вовремя. Проверьте интернет и повторите".into();
            }
            if r.is_connect() {
                return "Нет связи с сервером. Проверьте интернет и повторите".into();
            }
        }
        if let Some(io) = cause.downcast_ref::<std::io::Error>() {
            use std::io::ErrorKind::*;
            match io.kind() {
                PermissionDenied => return "Не удалось записать файлы: у лаунчера нет прав на эту папку. Выберите другую папку для игры".into(),
                StorageFull => return "На диске не хватает места. Освободите место и повторите".into(),
                _ => {}
            }
            // Windows: 112 — диск заполнен, 32 — файл занят другой программой
            match io.raw_os_error() {
                Some(112) | Some(28) => return "На диске не хватает места. Освободите место и повторите".into(),
                Some(32) => return "Файл занят другой программой. Закройте игру и повторите".into(),
                _ => {}
            }
        }
    }
    format!("{e:#}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn io_errors_become_plain_language() {
        let e = anyhow::Error::new(std::io::Error::from(std::io::ErrorKind::PermissionDenied)).context("запись");
        assert!(message(&e).contains("нет прав"));
        let e = anyhow::Error::new(std::io::Error::from_raw_os_error(112));
        assert!(message(&e).contains("не хватает места"));
    }

    #[test]
    fn unknown_error_keeps_text() {
        assert_eq!(message(&anyhow::anyhow!("что-то")), "что-то");
    }
}
