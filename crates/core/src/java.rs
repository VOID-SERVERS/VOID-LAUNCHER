//! Java: если подходящей нет, лаунчер скачивает JRE Eclipse Temurin (Adoptium) в свой каталог `runtimes/<версия>`.

use crate::game::CANCELLED;
use crate::sync::safe_rel;
use anyhow::{Context, Result, bail};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

const API: &str = "https://api.adoptium.net/v3";

#[derive(Debug, Deserialize)]
struct Asset {
    binary: Binary,
}

#[derive(Debug, Deserialize)]
struct Binary {
    package: Package,
}

#[derive(Debug, Deserialize)]
struct Package {
    link: String,
    checksum: String,
    size: u64,
}

fn os_name() -> &'static str {
    if cfg!(windows) { "windows" } else { "linux" }
}

fn arch_name() -> &'static str {
    if cfg!(target_arch = "aarch64") { "aarch64" } else { "x64" }
}

/// Находит или устанавливает Java нужной версии и возвращает путь к исполняемому файлу.
/// `progress(готово_байт, всего_байт)` вызывается во время скачивания.
pub fn ensure_java(major: u32, runtimes: &Path, stop: &AtomicBool, progress: &mut dyn FnMut(u64, u64)) -> Result<PathBuf> {
    if let Some(j) = crate::game::find_java(major, runtimes) {
        return Ok(j);
    }
    install(API, major, runtimes, stop, progress)?;
    crate::game::find_java(major, runtimes).with_context(|| format!("Java {major} установлена, но не запускается"))
}

fn install(api: &str, major: u32, runtimes: &Path, stop: &AtomicBool, progress: &mut dyn FnMut(u64, u64)) -> Result<()> {
    if stop.load(Ordering::Relaxed) {
        bail!(CANCELLED);
    }
    let http = reqwest::blocking::Client::builder()
        .user_agent(concat!("vrpg-launcher/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(900))
        .build()?;
    let url = format!("{api}/assets/latest/{major}/hotspot?architecture={}&image_type=jre&os={}", arch_name(), os_name());
    let assets: Vec<Asset> = http.get(url).send().context("не удалось связаться с сервером Java")?.error_for_status()?.json().context("некорректный ответ сервера Java")?;
    let pkg = assets.into_iter().next().with_context(|| format!("для Java {major} нет сборки под эту систему"))?.binary.package;
    if !pkg.link.starts_with("https://") {
        bail!("сервер Java вернул небезопасную ссылку");
    }
    let mut r = http.get(&pkg.link).send().context("не удалось скачать Java")?.error_for_status()?;
    let data = crate::minecraft::read_all(&mut r, stop, &mut |done| progress(done, pkg.size))?;
    let got: String = Sha256::digest(&data).iter().map(|b| format!("{b:02x}")).collect();
    if !got.eq_ignore_ascii_case(&pkg.checksum) {
        bail!("контрольная сумма Java не совпала, установка отменена");
    }
    let dest = runtimes.join(major.to_string());
    let tmp = runtimes.join(format!("{major}.tmp"));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp)?;
    let res = if pkg.link.ends_with(".zip") { unpack_zip(&data, &tmp, stop) } else { unpack_targz(&data, &tmp, stop) };
    if let Err(e) = res {
        let _ = std::fs::remove_dir_all(&tmp);
        return Err(e);
    }
    let _ = std::fs::remove_dir_all(&dest);
    std::fs::rename(&tmp, &dest)?;
    Ok(())
}

/// Убирает первый компонент пути (в архивах JRE это каталог `jdk-25...-jre`) и проверяет остаток.
fn strip_top(name: &str) -> Option<PathBuf> {
    let norm = name.replace('\\', "/");
    let rest = norm.split_once('/')?.1.trim_end_matches('/');
    if rest.is_empty() { None } else { safe_rel(rest).ok() }
}

fn unpack_zip(data: &[u8], dest: &Path, stop: &AtomicBool) -> Result<()> {
    let mut z = zip::ZipArchive::new(Cursor::new(data)).context("архив Java повреждён")?;
    for i in 0..z.len() {
        if stop.load(Ordering::Relaxed) {
            bail!(CANCELLED);
        }
        let mut f = z.by_index(i)?;
        let Some(rel) = strip_top(f.name()) else { continue };
        let out = dest.join(rel);
        if f.is_dir() {
            std::fs::create_dir_all(&out)?;
        } else {
            if let Some(p) = out.parent() {
                std::fs::create_dir_all(p)?;
            }
            let mut o = std::fs::File::create(&out)?;
            std::io::copy(&mut f, &mut o)?;
        }
    }
    Ok(())
}

fn unpack_targz(data: &[u8], dest: &Path, stop: &AtomicBool) -> Result<()> {
    let mut ar = tar::Archive::new(flate2::read::GzDecoder::new(data));
    for e in ar.entries()? {
        if stop.load(Ordering::Relaxed) {
            bail!(CANCELLED);
        }
        let mut e = e?;
        let name = e.path()?.to_string_lossy().into_owned();
        let Some(rel) = strip_top(&name) else { continue };
        let out = dest.join(rel);
        if e.header().entry_type().is_dir() {
            std::fs::create_dir_all(&out)?;
        } else if e.header().entry_type().is_file() {
            if let Some(p) = out.parent() {
                std::fs::create_dir_all(p)?;
            }
            e.unpack(&out)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("vrpg-java-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn top_component_is_stripped_and_unsafe_paths_dropped() {
        assert_eq!(strip_top("jdk-25-jre/bin/java.exe"), Some(PathBuf::from("bin").join("java.exe")));
        assert_eq!(strip_top("jdk-25-jre/"), None);
        assert_eq!(strip_top("jdk-25-jre/../evil"), None);
        assert_eq!(strip_top("onlyfile"), None);
    }

    #[test]
    fn zip_is_unpacked_without_top_directory() {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut w = zip::ZipWriter::new(&mut buf);
            let o = zip::write::SimpleFileOptions::default();
            w.start_file("jdk-25-jre/bin/java.exe", o).unwrap();
            w.write_all(b"exe").unwrap();
            w.start_file("jdk-25-jre/../escape.txt", o).unwrap();
            w.write_all(b"x").unwrap();
            w.finish().unwrap();
        }
        let d = tmp("zip");
        let zip_bytes = buf.into_inner();
        assert!(unpack_zip(&zip_bytes, &d, &AtomicBool::new(true)).is_err(), "отмена прерывает распаковку");
        unpack_zip(&zip_bytes, &d, &AtomicBool::new(false)).unwrap();
        assert_eq!(std::fs::read(d.join("bin").join("java.exe")).unwrap(), b"exe");
        assert!(!d.join("escape.txt").exists() && !d.parent().unwrap().join("escape.txt").exists());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn targz_is_unpacked_without_top_directory() {
        let mut tar_buf = Vec::new();
        {
            let mut b = tar::Builder::new(&mut tar_buf);
            let mut h = tar::Header::new_gnu();
            h.set_size(3);
            h.set_mode(0o755);
            h.set_cksum();
            b.append_data(&mut h, "jdk-25-jre/bin/java", &b"exe"[..]).unwrap();
            b.finish().unwrap();
        }
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        gz.write_all(&tar_buf).unwrap();
        let d = tmp("tgz");
        unpack_targz(&gz.finish().unwrap(), &d, &AtomicBool::new(false)).unwrap();
        assert_eq!(std::fs::read(d.join("bin").join("java")).unwrap(), b"exe");
        let _ = std::fs::remove_dir_all(d);
    }
}
