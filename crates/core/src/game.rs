//! Игра: профиль запуска из сборки, поиск Java, обновление файлов, запуск и постпроверка работающей игры.
//!
//! Сборка приносит `launch.json` (главный класс, classpath, аргументы). Лаунчер подставляет в него
//! каталог игры и SteamID, находит нужную Java и стартует процесс с ключом запуска в окружении.

use crate::api::Rules;
use crate::config::BuildSettings;
use crate::launch::{ENV_KEY, ENV_STEAM_ID, Prepared};
use crate::sync::{self, Manifest, Plan, Progress, Source};
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

const STATE_FILE: &str = ".vrpg/state.json";
const PROFILE_FILE: &str = "launch.json";

/// Что лаунчер помнит об установленной сборке.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct InstallState {
    pub revision: String,
}

pub fn read_state(root: &Path) -> Option<InstallState> {
    serde_json::from_str(&std::fs::read_to_string(root.join(STATE_FILE)).ok()?).ok()
}

fn write_state(root: &Path, s: &InstallState) -> Result<()> {
    let p = root.join(STATE_FILE);
    std::fs::create_dir_all(p.parent().unwrap())?;
    std::fs::write(p, serde_json::to_string_pretty(s)?)?;
    Ok(())
}

/// Состояние сборки на этом компьютере относительно эталона.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuildStatus {
    NotInstalled,
    UpdateAvailable,
    Ready,
}

/// Определяет статус по сохранённой ревизии и манифесту источника (локальная сверка файлов — при запуске).
pub fn status(root: &Path, remote: &Manifest) -> BuildStatus {
    match read_state(root) {
        None => BuildStatus::NotInstalled,
        Some(s) if s.revision != remote.revision => BuildStatus::UpdateAvailable,
        Some(_) => BuildStatus::Ready,
    }
}

/// Результат подготовки файлов к запуску.
#[derive(Debug, PartialEq)]
pub struct SyncReport {
    pub restored: usize,
    pub downloaded: usize,
    pub removed: usize,
    /// Моды игрока, выключенные, потому что такой же мод есть в сборке.
    pub disabled: Vec<String>,
    /// Настройки (`путь#ключ`), которые поменяли и игрок, и сборка: остались значения игрока.
    pub conflicts: Vec<String>,
    /// Настройки, в которые изменения сборки перенести не удалось.
    pub skipped: Vec<String>,
}

/// Проверка файлов → удаление лишнего → докачка. В конце повторная сверка: расхождение — ошибка.
pub fn update(root: &Path, src: &dyn Source, rules: &Rules, progress: &mut dyn FnMut(Progress)) -> Result<(Manifest, SyncReport)> {
    std::fs::create_dir_all(root)?;
    let m = src.manifest()?;
    let plan = sync::plan(root, &m, rules, progress)?;
    let merges = sync::apply(root, &plan, src, progress)?;
    let again = sync::plan(root, &m, rules, &mut |_| {})?;
    if !again.is_clean() {
        bail!("файлы сборки не совпали с эталоном после обновления");
    }
    write_state(root, &InstallState { revision: m.revision.clone() })?;
    // прежний манифест — в историю до замены: у ставивших старым лаунчером её может не быть
    if let Some(old) = crate::files::read_manifest(root) {
        crate::content::remember_pack(root, &old)?;
    }
    crate::files::save_manifest(root, &m)?;
    crate::content::remember_pack(root, &m)?;
    let dropped = crate::content::drop_removed(root, &m)?;
    crate::content::apply_off(root, &m, rules)?;
    let mut disabled = crate::modrinth::disable_duplicates(root, &m)?;
    disabled.extend(crate::content::disable_forbidden(root, &m, rules)?);
    let report = SyncReport { restored: plan.restored, downloaded: plan.download.len(), removed: plan.delete.len() + dropped, disabled, conflicts: merges.conflicts, skipped: merges.skipped };
    Ok((m, report))
}

/// Куда на время безопасного режима убираются моды игрока (вне `mods`, поэтому игра их не видит).
const SAFE_STASH: &str = ".safe-mode";

/// Безопасный режим: убирает моды игрока (`mods/user_*.jar`) из игры. Возвращает их при уничтожении значения,
/// то есть при любом выходе из запуска; если лаунчер был убит, моды вернёт [`restore_user_mods`] при следующем запуске.
pub struct SafeMode {
    root: PathBuf,
}

impl SafeMode {
    pub fn enable(root: &Path) -> Result<SafeMode> {
        let guard = SafeMode { root: root.to_path_buf() };
        let mods = root.join("mods");
        if !mods.is_dir() {
            return Ok(guard);
        }
        let stash = root.join(SAFE_STASH);
        std::fs::create_dir_all(&stash)?;
        for entry in std::fs::read_dir(&mods)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with("user_") && name.ends_with(".jar") {
                std::fs::rename(entry.path(), stash.join(&name))
                    .with_context(|| format!("безопасный режим: не удалось убрать мод {name}"))?;
            }
        }
        Ok(guard)
    }
}

impl Drop for SafeMode {
    fn drop(&mut self) {
        let _ = restore_user_mods(&self.root);
    }
}

/// Возвращает моды, убранные безопасным режимом. Если мод с таким именем уже поставлен заново, остаётся новый.
pub fn restore_user_mods(root: &Path) -> Result<()> {
    let stash = root.join(SAFE_STASH);
    if !stash.is_dir() {
        return Ok(());
    }
    let mods = root.join("mods");
    std::fs::create_dir_all(&mods)?;
    for entry in std::fs::read_dir(&stash)? {
        let entry = entry?;
        let target = mods.join(entry.file_name());
        if target.exists() {
            std::fs::remove_file(entry.path())?;
        } else {
            std::fs::rename(entry.path(), target)?;
        }
    }
    std::fs::remove_dir(&stash)?;
    Ok(())
}

/// Источник, который прекращает докачку, как только выставлен флаг отмены.
struct Cancellable<'a> {
    inner: &'a dyn Source,
    stop: &'a AtomicBool,
}

struct CancelWriter<'a> {
    out: &'a mut dyn std::io::Write,
    stop: &'a AtomicBool,
}

impl std::io::Write for CancelWriter<'_> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if self.stop.load(Ordering::Relaxed) {
            // не Interrupted: io::copy повторяет такие ошибки бесконечно
            return Err(std::io::Error::other(CANCELLED));
        }
        self.out.write(buf)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.out.flush()
    }
}

pub const CANCELLED: &str = "отменено";

impl Source for Cancellable<'_> {
    fn manifest(&self) -> Result<Manifest> {
        self.inner.manifest()
    }
    fn fetch(&self, path: &str, out: &mut dyn std::io::Write) -> Result<()> {
        if self.stop.load(Ordering::Relaxed) {
            bail!(CANCELLED);
        }
        self.inner.fetch(path, &mut CancelWriter { out, stop: self.stop })
    }
    fn fetch_external(&self, url: &str, out: &mut dyn std::io::Write) -> Result<()> {
        if self.stop.load(Ordering::Relaxed) {
            bail!(CANCELLED);
        }
        self.inner.fetch_external(url, &mut CancelWriter { out, stop: self.stop })
    }
}

/// То же, что [`update`], но докачку можно прервать флагом `stop`.
pub fn update_cancellable(root: &Path, src: &dyn Source, rules: &Rules, progress: &mut dyn FnMut(Progress), stop: &AtomicBool) -> Result<(Manifest, SyncReport)> {
    update(root, &Cancellable { inner: src, stop }, rules, progress)
}

/// Профиль запуска из сборки.
#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Profile {
    /// Нужная мажорная версия Java.
    pub java: u32,
    #[serde(rename = "mainClass")]
    pub main_class: String,
    pub classpath: Vec<String>,
    #[serde(default, rename = "jvmArgs")]
    pub jvm_args: Vec<String>,
    #[serde(default, rename = "gameArgs")]
    pub game_args: Vec<String>,
    /// Пути classpath уже абсолютные: так делает установщик Minecraft, из файла сборки это поле не читается.
    #[serde(skip)]
    pub absolute_classpath: bool,
}

pub fn read_profile(root: &Path) -> Result<Profile> {
    let text = std::fs::read_to_string(root.join(PROFILE_FILE)).context("в сборке нет launch.json")?;
    serde_json::from_str(&text).context("launch.json повреждён")
}

pub const NO_NICK: &str = "Ваш ник в Steam не подходит для игры. Укажите свой в настройках лаунчера: 3–16 латинских букв, цифр или «_».";

/// Ник, с которым запустится игра.
pub fn player_nick(steam_id: u64) -> Result<String> {
    let custom = crate::config::Config::load()?.ui.nick;
    crate::steam::game_nick(&custom, crate::steam::persona_name(steam_id).as_deref()).context(NO_NICK)
}

fn subst(s: &str, root: &Path, steam_id: u64, nick: &str) -> String {
    let s = s.replace("${game_dir}", &root.to_string_lossy()).replace("${steam_id}", &steam_id.to_string());
    s.replace("${player_name}", nick)
}

/// Java на Windows не открывает внутреннее соединение (`Selector`), если её временная папка лежит по пути
/// с не-ASCII символами (имя пользователя кириллицей): игра падает при запуске. По `TEMP` это не определить
/// (он бывает записан коротким именем `6AA3~1`), поэтому на Windows папка сокетов всегда своя, латинская.
fn socket_dir(windows: bool, public: Option<PathBuf>) -> Option<PathBuf> {
    let dir = public.filter(|_| windows)?.join("void-launcher").join("tmp");
    dir.to_string_lossy().is_ascii().then_some(dir)
}

/// Собирает аргументы Java: память, пользовательские аргументы, профиль, classpath, главный класс, аргументы игры.
pub fn java_args(root: &Path, p: &Profile, s: &BuildSettings, steam_id: u64, nick: &str) -> Result<Vec<String>> {
    let mut a = Vec::new();
    let mem = if s.memory_mb == 0 { 4096 } else { s.memory_mb.clamp(512, 65536) };
    a.push(format!("-Xmx{mem}M"));
    if let Some(dir) = socket_dir(cfg!(windows), std::env::var_os("PUBLIC").map(PathBuf::from)) {
        if std::fs::create_dir_all(&dir).is_ok() {
            a.push(format!("-Djdk.net.unixdomain.tmpdir={}", dir.display()));
        }
    }
    a.extend(s.jvm_args.split_whitespace().map(str::to_string));
    a.extend(p.jvm_args.iter().map(|x| subst(x, root, steam_id, nick)));
    let sep = if cfg!(windows) { ";" } else { ":" };
    let mut cp = Vec::new();
    for rel in &p.classpath {
        if p.absolute_classpath {
            cp.push(rel.clone());
        } else {
            cp.push(root.join(sync::safe_rel(rel)?).to_string_lossy().into_owned());
        }
    }
    a.push("-cp".into());
    a.push(cp.join(sep));
    a.push(p.main_class.clone());
    a.extend(p.game_args.iter().map(|x| subst(x, root, steam_id, nick)));
    if s.width > 0 && s.height > 0 {
        a.extend(["--width".into(), s.width.to_string(), "--height".into(), s.height.to_string()]);
    }
    if s.fullscreen {
        a.push("--fullscreen".into());
    }
    Ok(a)
}

/// Выделяет мажорную версию Java из вывода `java -version`: `"25.0.1"` → 25, `"1.8.0_402"` → 8.
pub fn parse_java_major(output: &str) -> Option<u32> {
    let start = output.find('"')? + 1;
    let ver = &output[start..start + output[start..].find('"')?];
    let mut parts = ver.split(['.', '_', '-', '+']);
    let first: u32 = parts.next()?.parse().ok()?;
    if first == 1 { parts.next()?.parse().ok() } else { Some(first) }
}

fn java_major_of(java: &Path) -> Option<u32> {
    let out = crate::command(java).arg("-version").stdin(Stdio::null()).output().ok()?;
    parse_java_major(&String::from_utf8_lossy(&out.stderr)).or_else(|| parse_java_major(&String::from_utf8_lossy(&out.stdout)))
}

/// Ищет Java нужной версии: сначала собственная копия лаунчера, затем JAVA_HOME, PATH и типовые каталоги.
pub fn find_java(major: u32, runtimes_dir: &Path) -> Option<PathBuf> {
    let exe = if cfg!(windows) { "java.exe" } else { "java" };
    let mut cands: Vec<PathBuf> = vec![runtimes_dir.join(major.to_string()).join("bin").join(exe)];
    if let Ok(h) = std::env::var("JAVA_HOME") {
        cands.push(Path::new(&h).join("bin").join(exe));
    }
    cands.push(PathBuf::from(exe));
    let roots: &[&str] = if cfg!(windows) {
        &["C:\\Program Files\\Java", "C:\\Program Files\\Eclipse Adoptium", "C:\\Program Files\\Microsoft", "C:\\Program Files\\Zulu", "C:\\Program Files\\BellSoft"]
    } else {
        &["/usr/lib/jvm", "/opt/java", "/opt"]
    };
    for r in roots {
        if let Ok(rd) = std::fs::read_dir(r) {
            for e in rd.flatten() {
                cands.push(e.path().join("bin").join(exe));
            }
        }
    }
    cands.into_iter().find(|c| (c.is_absolute().then(|| c.is_file()).unwrap_or(true)) && java_major_of(c) == Some(major))
}

/// Запускает игру. Ключ и SteamID передаются только в окружении дочернего процесса.
pub fn start(root: &Path, java: &Path, s: &BuildSettings, prepared: &Prepared) -> Result<Child> {
    start_profile(root, &read_profile(root)?, java, s, prepared)
}

pub fn start_profile(root: &Path, profile: &Profile, java: &Path, s: &BuildSettings, prepared: &Prepared) -> Result<Child> {
    // ник нужен только профилю, где он подставляется
    let needs_nick = profile.jvm_args.iter().chain(&profile.game_args).any(|a| a.contains("${player_name}"));
    let nick = if needs_nick { player_nick(prepared.steam_id)? } else { String::new() };
    let args = java_args(root, profile, s, prepared.steam_id, &nick)?;
    crate::command(java)
        .args(args)
        .current_dir(root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env(ENV_KEY, &prepared.key)
        .env(ENV_STEAM_ID, prepared.steam_id.to_string())
        .spawn()
        .with_context(|| format!("не удалось запустить {}", java.display()))
}

/// Останавливает игру вместе с дочерними процессами. На Windows `java.exe` из PATH часто лишь заглушка,
/// которая запускает настоящую JVM отдельным процессом: простой `kill` оставил бы игру работать.
fn kill_tree(child: &mut Child) {
    #[cfg(windows)]
    {
        let _ = crate::command("taskkill").args(["/PID", &child.id().to_string(), "/T", "/F"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
    }
    let _ = child.kill();
}

/// Почему игра остановлена лаунчером.
#[derive(Debug, PartialEq)]
pub enum GuardOutcome {
    /// Игра закрылась сама.
    Exited(Option<i32>),
    /// Файлы перестали совпадать с эталоном, игра остановлена.
    Tampered(Vec<String>),
    /// Лаунчер остановил игру по запросу.
    Stopped,
}

/// Следит за работающей игрой: пока процесс жив, периодически сверяет файлы с эталоном.
/// При расхождении убивает процесс. `interval` — пауза между сверками.
pub fn guard(root: &Path, m: &Manifest, rules: &Rules, child: &mut Child, interval: Duration, stop: &AtomicBool) -> Result<GuardOutcome> {
    let tick = Duration::from_millis(250);
    let mut waited = Duration::ZERO;
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(GuardOutcome::Exited(status.code()));
        }
        if stop.load(Ordering::Relaxed) {
            kill_tree(child);
            let _ = child.wait();
            return Ok(GuardOutcome::Stopped);
        }
        std::thread::sleep(tick);
        waited += tick;
        if waited < interval {
            continue;
        }
        waited = Duration::ZERO;
        let p: Plan = sync::plan(root, m, rules, &mut |_| {})?;
        if !p.is_clean() {
            kill_tree(child);
            let _ = child.wait();
            let mut bad: Vec<String> = p.download.iter().map(|f| f.path.clone()).collect();
            bad.extend(p.delete);
            return Ok(GuardOutcome::Tampered(bad));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;
    use crate::sync::FileEntry;

    #[test]
    fn windows_gets_ascii_socket_dir() {
        let public = Some(PathBuf::from("C:/Users/Public"));
        assert_eq!(socket_dir(true, public.clone()), Some(PathBuf::from("C:/Users/Public/void-launcher/tmp")));
        assert_eq!(socket_dir(false, public), None);
        assert_eq!(socket_dir(true, Some(PathBuf::from("C:/Общие"))), None);
        assert_eq!(socket_dir(true, None), None);
    }
    use sha2::{Digest, Sha256};
    use std::collections::HashMap;

    struct MemSource(Manifest, HashMap<String, Vec<u8>>);
    impl Source for MemSource {
        fn manifest(&self) -> Result<Manifest> {
            Ok(self.0.clone())
        }
        fn fetch(&self, path: &str, out: &mut dyn std::io::Write) -> Result<()> {
            out.write_all(self.1.get(path).context("нет файла")?)?;
            Ok(())
        }
    }

    fn entry(path: &str, data: &[u8]) -> FileEntry {
        let h: String = Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect();
        FileEntry { path: path.into(), sha256: h, size: data.len() as u64, url: String::new() }
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("vrpg-game-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn source(rev: &str) -> MemSource {
        let files = HashMap::from([("mods/a.jar".to_string(), b"aaa".to_vec()), ("launch.json".to_string(), b"{}".to_vec())]);
        let m = Manifest {
            version: 1,
            build: "t".into(),
            revision: rev.into(),
            managed: vec!["mods".into()],
            files: vec![entry("mods/a.jar", b"aaa"), entry("launch.json", b"{}")],
        };
        MemSource(m, files)
    }

    #[test]
    fn java_version_parsing() {
        assert_eq!(parse_java_major("openjdk version \"25.0.1\" 2026-01-20"), Some(25));
        assert_eq!(parse_java_major("java version \"1.8.0_402\""), Some(8));
        assert_eq!(parse_java_major("openjdk version \"21\" 2023-09-19"), Some(21));
        assert_eq!(parse_java_major("ничего"), None);
    }

    #[test]
    fn status_follows_revision() {
        let root = tmp("status");
        let src = source("r1");
        assert_eq!(status(&root, &src.0), BuildStatus::NotInstalled);
        let (_, rep) = update(&root, &src, &Rules::default(), &mut |_| {}).unwrap();
        assert_eq!(rep, SyncReport { restored: 0, downloaded: 2, removed: 0, disabled: vec![], conflicts: vec![], skipped: vec![] });
        assert_eq!(status(&root, &src.0), BuildStatus::Ready);
        assert_eq!(status(&root, &source("r2").0), BuildStatus::UpdateAvailable);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn update_repairs_tampered_and_extra_files() {
        let root = tmp("repair");
        let src = source("r1");
        update(&root, &src, &Rules::default(), &mut |_| {}).unwrap();
        std::fs::write(root.join("mods/a.jar"), b"hacked").unwrap();
        std::fs::write(root.join("mods/cheat.jar"), b"x").unwrap();
        let (_, rep) = update(&root, &src, &Rules::default(), &mut |_| {}).unwrap();
        assert_eq!(rep, SyncReport { restored: 1, downloaded: 1, removed: 1, disabled: vec![], conflicts: vec![], skipped: vec![] });
        assert_eq!(std::fs::read(root.join("mods/a.jar")).unwrap(), b"aaa");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn java_args_substitute_and_order() {
        let root = PathBuf::from("G");
        let p = Profile {
            java: 25,
            main_class: "Main".into(),
            classpath: vec!["libs/a.jar".into(), "libs/b.jar".into()],
            jvm_args: vec!["-Dgame=${game_dir}".into()],
            game_args: vec!["--steam".into(), "${steam_id}".into(), "${player_name}".into()],
            absolute_classpath: false,
        };
        let s = BuildSettings { memory_mb: 6000, jvm_args: "-XX:+UseG1GC -Dx=1".into(), ..Default::default() };
        let a = java_args(&root, &p, &s, 7, "Nick").unwrap();
        assert_eq!(a[0], "-Xmx6000M");
        let user = a.iter().position(|x| x == "-XX:+UseG1GC").unwrap();
        assert_eq!(a[user + 1], "-Dx=1");
        assert!(a.contains(&"-Dgame=G".to_string()));
        let cp = a.iter().position(|x| x == "-cp").unwrap();
        assert!(a[cp + 1].contains("a.jar") && a[cp + 1].contains("b.jar"));
        assert_eq!(&a[cp + 2..], ["Main", "--steam", "7", "Nick"]);
        let bad = Profile { classpath: vec!["../x.jar".into()], ..p };
        assert!(java_args(&root, &bad, &s, 7, "Nick").is_err());
    }

    fn sleeper() -> Child {
        if cfg!(windows) {
            Command::new("ping").args(["-n", "30", "127.0.0.1"]).stdout(Stdio::null()).spawn().unwrap()
        } else {
            Command::new("sleep").arg("30").spawn().unwrap()
        }
    }

    #[test]
    fn guard_kills_game_when_files_change() {
        let root = tmp("guard");
        let src = source("r1");
        let (m, _) = update(&root, &src, &Rules::default(), &mut |_| {}).unwrap();
        let mut child = sleeper();
        std::fs::write(root.join("mods/a.jar"), b"injected").unwrap();
        let out = guard(&root, &m, &Rules::default(), &mut child, Duration::from_millis(300), &AtomicBool::new(false)).unwrap();
        assert_eq!(out, GuardOutcome::Tampered(vec!["mods/a.jar".to_string()]));
        assert!(child.try_wait().unwrap().is_some(), "игра должна быть остановлена");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn guard_can_be_stopped_and_leaves_no_process() {
        let root = tmp("guard-stop");
        let src = source("r1");
        let (m, _) = update(&root, &src, &Rules::default(), &mut |_| {}).unwrap();
        let mut child = sleeper();
        let stop = AtomicBool::new(true);
        let out = guard(&root, &m, &Rules::default(), &mut child, Duration::from_secs(60), &stop).unwrap();
        assert_eq!(out, GuardOutcome::Stopped);
        assert!(child.try_wait().unwrap().is_some());
        let _ = std::fs::remove_dir_all(root);
    }
}

#[cfg(test)]
mod safe_mode_tests {
    use super::*;

    #[test]
    fn hides_only_player_mods_and_brings_them_back() {
        let root = std::env::temp_dir().join(format!("void-safe-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("mods")).unwrap();
        for f in ["core.jar", "user_minimap.jar"] {
            std::fs::write(root.join("mods").join(f), f).unwrap();
        }
        let safe = SafeMode::enable(&root).unwrap();
        assert!(root.join("mods/core.jar").exists(), "мод сборки остаётся");
        assert!(!root.join("mods/user_minimap.jar").exists(), "мод игрока убран");
        drop(safe);
        assert!(root.join("mods/user_minimap.jar").exists());
        assert!(!root.join(SAFE_STASH).exists());
        let _ = std::fs::remove_dir_all(root);
    }
}
