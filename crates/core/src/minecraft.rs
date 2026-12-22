//! Установка Minecraft и NeoForge из официальных источников с проверкой SHA-1 и сборка профиля запуска.
//!
//! Нужна, когда сборка не приносит свой `launch.json`: клиент, библиотеки и ресурсы берутся у Mojang,
//! NeoForge ставит его официальный установщик. Если источник недоступен, используется зеркало
//! (`<mirror>?url=<исходный адрес>`). Хэш защищает только тогда, когда он сам получен из источника:
//! список версий и `.sha1` установщика, взятые через зеркало, доверяются зеркалу (панели).

use crate::game::{CANCELLED, Profile};
use anyhow::{Context, Result, bail};
use serde_json::Value;
use sha1::{Digest, Sha1};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

#[derive(Debug, Clone)]
pub struct Endpoints {
    pub version_manifest: String,
    pub resources: String,
    pub neoforge_maven: String,
    pub mirror: Option<String>,
}

impl Endpoints {
    pub fn official(mirror: Option<String>) -> Self {
        Self {
            version_manifest: "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json".into(),
            resources: "https://resources.download.minecraft.net".into(),
            neoforge_maven: "https://maven.neoforged.net/releases".into(),
            mirror,
        }
    }
}

struct Net<'a> {
    http: reqwest::blocking::Client,
    ep: &'a Endpoints,
    stop: &'a AtomicBool,
}

/// Читает поток кусками и прерывается, как только поднят `stop`: отмена не ждёт конца большого файла.
pub(crate) fn read_all(r: &mut dyn std::io::Read, stop: &AtomicBool, progress: &mut dyn FnMut(u64)) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    let mut buf = vec![0u8; 128 * 1024];
    loop {
        if stop.load(Ordering::Relaxed) {
            bail!(CANCELLED);
        }
        let n = r.read(&mut buf)?;
        if n == 0 {
            return Ok(data);
        }
        data.extend_from_slice(&buf[..n]);
        progress(data.len() as u64);
    }
}

/// Ждёт процесс, убивая его при отмене. Возвращает успех и стандартный вывод.
fn wait_cancellable(mut cmd: std::process::Command, stop: &AtomicBool) -> Result<(bool, Vec<u8>)> {
    use std::process::Stdio;
    if stop.load(Ordering::Relaxed) {
        bail!(CANCELLED);
    }
    let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    // каналы читаем в своих потоках, иначе заполненный буфер остановит процесс
    fn drain(s: Option<impl std::io::Read + Send + 'static>) -> std::thread::JoinHandle<Vec<u8>> {
        std::thread::spawn(move || {
            let mut v = Vec::new();
            if let Some(mut s) = s {
                let _ = s.read_to_end(&mut v);
            }
            v
        })
    }
    let out = drain(child.stdout.take());
    let err = drain(child.stderr.take());
    let status = loop {
        if let Some(s) = child.try_wait()? {
            break s;
        }
        if stop.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            // потоки чтения не ждём: дочерние процессы могли унаследовать каналы
            bail!(CANCELLED);
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    };
    let _ = err.join();
    Ok((status.success(), out.join().unwrap_or_default()))
}

fn sha1_hex(b: &[u8]) -> String {
    hex::encode(Sha1::digest(b))
}

impl Net<'_> {
    fn get_direct(&self, url: &str) -> Result<Vec<u8>> {
        let mut r = self.http.get(url).send()?.error_for_status()?;
        read_all(&mut r, self.stop, &mut |_| {})
    }

    fn get(&self, url: &str, sha1: Option<&str>) -> Result<Vec<u8>> {
        if self.stop.load(Ordering::Relaxed) {
            bail!(CANCELLED);
        }
        let mut urls = vec![url.to_string()];
        if let Some(m) = &self.ep.mirror {
            let q: String = url::form_urlencoded::byte_serialize(url.as_bytes()).collect();
            urls.push(format!("{m}?url={q}"));
        }
        let mut last = None;
        for u in urls {
            match self.get_direct(&u) {
                Ok(b) if sha1.is_none_or(|s| sha1_hex(&b).eq_ignore_ascii_case(s)) => return Ok(b),
                Ok(_) => last = Some(anyhow::anyhow!("контрольная сумма не совпала")),
                // при отмене к зеркалу не идём
                Err(_) if self.stop.load(Ordering::Relaxed) => bail!(CANCELLED),
                Err(e) => last = Some(e),
            }
        }
        Err(last.unwrap()).with_context(|| format!("не удалось скачать {url}"))
    }

    /// Кладёт файл на место, если его нет или он не совпадает с хэшем.
    fn file(&self, url: &str, path: &Path, sha1: &str) -> Result<()> {
        if std::fs::read(path).is_ok_and(|b| sha1_hex(&b).eq_ignore_ascii_case(sha1)) {
            return Ok(());
        }
        let body = self.get(url, Some(sha1))?;
        write(path, &body)
    }
}

fn write(path: &Path, body: &[u8]) -> Result<()> {
    std::fs::create_dir_all(path.parent().context("нет каталога")?)?;
    let mut part = path.as_os_str().to_owned();
    part.push(".part");
    std::fs::write(&part, body)?;
    if path.exists() {
        std::fs::remove_file(path)?;
    }
    std::fs::rename(part, path)?;
    Ok(())
}

fn str_of<'a>(v: &'a Value, key: &str) -> Result<&'a str> {
    v[key].as_str().with_context(|| format!("в описании версии нет поля {key}"))
}

/// Подходит ли элемент описания под эту систему (поле `rules`).
fn allowed(rules: &Value) -> bool {
    let Some(rules) = rules.as_array() else { return true };
    let os = if cfg!(windows) { "windows" } else if cfg!(target_os = "macos") { "osx" } else { "linux" };
    let mut ok = false;
    for r in rules {
        // правила с `features` (демо, своё разрешение) лаунчер не включает
        let matches = r.get("features").is_none()
            && r["os"]["name"].as_str().is_none_or(|n| n == os)
            && r["os"]["arch"].as_str().is_none_or(|a| a == std::env::consts::ARCH);
        if matches {
            ok = r["action"] == "allow";
        }
    }
    ok
}

fn safe_join(base: &Path, rel: &str) -> Result<PathBuf> {
    Ok(base.join(crate::sync::safe_rel(rel)?))
}

fn version_json(dir: &Path, id: &str) -> PathBuf {
    dir.join("versions").join(id).join(format!("{id}.json"))
}

fn client_jar(dir: &Path, id: &str) -> PathBuf {
    dir.join("versions").join(id).join(format!("{id}.jar"))
}

/// Клиент, библиотеки и ресурсы ванильной версии. `progress(сделано, всего)`.
fn install_vanilla(net: &Net, dir: &Path, mc: &str, progress: &mut dyn FnMut(u64, u64)) -> Result<Value> {
    crate::sync::safe_rel(mc)?;
    let path = version_json(dir, mc);
    let json: Value = match net.get(&net.ep.version_manifest, None) {
        Ok(bytes) => {
            let list: Value = serde_json::from_slice(&bytes).context("список версий повреждён")?;
            let v = list["versions"].as_array().into_iter().flatten().find(|v| v["id"] == mc).with_context(|| format!("версии Minecraft {mc} нет в списке Mojang"))?;
            net.file(str_of(v, "url")?, &path, str_of(v, "sha1")?)?;
            serde_json::from_slice(&std::fs::read(&path)?)?
        }
        // без сети запускаем уже установленное
        Err(e) => serde_json::from_slice(&std::fs::read(&path).map_err(|_| e)?)?,
    };

    let client = &json["downloads"]["client"];
    let libs: Vec<&Value> = json["libraries"].as_array().into_iter().flatten().filter(|l| allowed(&l["rules"]) && l["downloads"]["artifact"].is_object()).collect();
    let index_meta = &json["assetIndex"];
    let index_id = str_of(index_meta, "id")?;
    crate::sync::safe_rel(index_id)?;
    let index_path = dir.join("assets").join("indexes").join(format!("{index_id}.json"));
    net.file(str_of(index_meta, "url")?, &index_path, str_of(index_meta, "sha1")?)?;
    let index: Value = serde_json::from_slice(&std::fs::read(&index_path)?).context("список ресурсов повреждён")?;
    let objects = index["objects"].as_object().context("в списке ресурсов нет objects")?;

    // Один путь — одна задача: у разных ресурсов бывает общий хэш, и два потока писали бы в один файл.
    let mut tasks: BTreeMap<PathBuf, Task> = BTreeMap::new();
    tasks.insert(client_jar(dir, mc), Task::new(str_of(client, "url")?, str_of(client, "sha1")?, None));
    for l in libs {
        let a = &l["downloads"]["artifact"];
        tasks.insert(safe_join(&dir.join("libraries"), str_of(a, "path")?)?, Task::new(str_of(a, "url")?, str_of(a, "sha1")?, None));
    }
    for o in objects.values() {
        let hash = str_of(o, "hash")?;
        if hash.len() != 40 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            bail!("недопустимый хэш ресурса");
        }
        let url = format!("{}/{}/{hash}", net.ep.resources, &hash[..2]);
        tasks.insert(dir.join("assets").join("objects").join(&hash[..2]).join(hash), Task::new(&url, hash, o["size"].as_u64()));
    }
    download_all(net, tasks.into_iter().collect(), progress)?;
    Ok(json)
}

struct Task {
    url: String,
    sha1: String,
    /// Ресурсов тысячи: существующие сверяем по размеру, а не по хэшу (скачанные всегда по хэшу).
    size: Option<u64>,
}

impl Task {
    fn new(url: &str, sha1: &str, size: Option<u64>) -> Self {
        Self { url: url.into(), sha1: sha1.into(), size }
    }
}

/// Файлы мелкие, и по одному они качаются в разы дольше: время уходит на ожидание ответа.
const PARALLEL: usize = 16;

/// Качает задачи в несколько потоков; после первой ошибки новые не берутся. `progress` зовётся в этом потоке.
fn download_all(net: &Net, tasks: Vec<(PathBuf, Task)>, progress: &mut dyn FnMut(u64, u64)) -> Result<()> {
    let total = tasks.len() as u64;
    let next = AtomicUsize::new(0);
    let failed = AtomicBool::new(false);
    let (tx, rx) = std::sync::mpsc::channel::<Result<()>>();
    std::thread::scope(|scope| {
        for _ in 0..PARALLEL.min(tasks.len()) {
            let (tx, tasks, next, failed) = (tx.clone(), &tasks, &next, &failed);
            scope.spawn(move || {
                while !failed.load(Ordering::Relaxed) {
                    let Some((path, task)) = tasks.get(next.fetch_add(1, Ordering::Relaxed)) else { break };
                    let present = task.size.is_some() && std::fs::metadata(path).map(|m| m.len()).ok() == task.size;
                    let result = if present { Ok(()) } else { net.file(&task.url, path, &task.sha1) };
                    if result.is_err() {
                        failed.store(true, Ordering::Relaxed);
                    }
                    if tx.send(result).is_err() {
                        break;
                    }
                }
            });
        }
        drop(tx);
        let mut done = 0;
        let mut first_error = None;
        for result in rx {
            match result {
                Ok(()) => {
                    done += 1;
                    progress(done, total);
                }
                Err(e) => {
                    first_error.get_or_insert(e);
                }
            }
        }
        first_error.map_or(Ok(()), Err)
    })
}

/// Запускает официальный установщик NeoForge для клиента.
pub fn run_neoforge_installer(java: &Path, installer: &Path, dir: &Path, stop: &AtomicBool) -> Result<()> {
    // установщик требует этот файл, как у официального лаунчера
    let profiles = dir.join("launcher_profiles.json");
    if !profiles.exists() {
        std::fs::write(&profiles, "{\"profiles\":{}}")?;
    }
    let mut cmd = std::process::Command::new(java);
    cmd.arg("-jar").arg(installer).arg("--install-client").arg(dir).current_dir(dir);
    let (ok, stdout) = wait_cancellable(cmd, stop).context("не удалось запустить установщик NeoForge")?;
    if !ok {
        let text = String::from_utf8_lossy(&stdout);
        let tail: Vec<&str> = text.lines().rev().take(5).collect();
        bail!("установщик NeoForge завершился с ошибкой: {}", tail.into_iter().rev().collect::<Vec<_>>().join(" | "));
    }
    Ok(())
}

/// Что ставить: версия Minecraft и, для NeoForge, версия загрузчика.
pub struct Request<'a> {
    pub mc_version: &'a str,
    pub loader: &'a str,
    pub loader_version: &'a str,
    pub java_major: u32,
}

/// Ставит всё нужное в `dir` и возвращает профиль запуска с абсолютными путями.
pub fn prepare(
    dir: &Path,
    req: &Request,
    ep: &Endpoints,
    stop: &AtomicBool,
    installer: &dyn Fn(&Path, &Path) -> Result<()>,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<Profile> {
    let http = reqwest::blocking::Client::builder()
        .user_agent(concat!("vrpg-launcher/", env!("CARGO_PKG_VERSION")))
        .timeout(std::time::Duration::from_secs(600))
        .build()?;
    let net = Net { http, ep, stop };
    std::fs::create_dir_all(dir)?;
    let vanilla = install_vanilla(&net, dir, req.mc_version, progress)?;
    let (child, id) = match req.loader {
        "" | "vanilla" => (None, req.mc_version.to_string()),
        "neoforge" => {
            let v = req.loader_version;
            crate::sync::safe_rel(v)?;
            let id = format!("neoforge-{v}");
            let path = version_json(dir, &id);
            // установщик пишет описание версии до конца работы: метка отличает прерванную установку от готовой
            let marker = path.with_file_name(".installing");
            if !path.is_file() || marker.is_file() {
                let url = format!("{}/net/neoforged/neoforge/{v}/neoforge-{v}-installer.jar", ep.neoforge_maven);
                let sha = String::from_utf8(net.get(&format!("{url}.sha1"), None)?).context("хэш установщика повреждён")?;
                let jar = dir.join("installers").join(format!("neoforge-{v}-installer.jar"));
                net.file(&url, &jar, sha.trim())?;
                write(&marker, b"")?;
                let _ = std::fs::remove_file(&path);
                installer(&jar, dir)?;
                std::fs::remove_file(&marker)?;
            }
            let json: Value = serde_json::from_slice(&std::fs::read(&path).with_context(|| format!("установщик не создал {}", path.display()))?)?;
            (Some(json), id)
        }
        other => bail!("загрузчик «{other}» пока не поддерживается"),
    };
    profile(dir, req, &vanilla, child.as_ref(), &id)
}

/// Ключ библиотеки без версии: `group:artifact[:classifier]`.
fn lib_key(name: &str) -> String {
    let mut p: Vec<&str> = name.split(':').collect();
    if p.len() > 2 {
        p.remove(2);
    }
    p.join(":")
}

/// Путь библиотеки по координатам `group:artifact:version[:classifier]`.
fn maven_path(name: &str) -> Option<String> {
    let p: Vec<&str> = name.split(':').collect();
    let (g, a, v) = (p.first()?, p.get(1)?, p.get(2)?);
    let tail = p.get(3).map(|c| format!("-{c}")).unwrap_or_default();
    Some(format!("{}/{a}/{v}/{a}-{v}{tail}.jar", g.replace('.', "/")))
}

/// Аргументы из списка: строки и объекты с правилами.
fn args_of(list: &Value) -> Vec<String> {
    let mut out = Vec::new();
    for a in list.as_array().into_iter().flatten() {
        match a {
            Value::String(s) => out.push(s.clone()),
            Value::Object(_) if allowed(&a["rules"]) => match &a["value"] {
                Value::String(s) => out.push(s.clone()),
                v => out.extend(v.as_array().into_iter().flatten().filter_map(|x| x.as_str().map(str::to_string))),
            },
            _ => {}
        }
    }
    out
}

/// Объединяет описание ванильной версии и загрузчика (`inheritsFrom`) в профиль запуска.
fn profile(dir: &Path, req: &Request, vanilla: &Value, child: Option<&Value>, id: &str) -> Result<Profile> {
    let libraries = dir.join("libraries");
    let mut seen = std::collections::HashSet::new();
    let mut classpath = Vec::new();
    for json in child.into_iter().chain(std::iter::once(vanilla)) {
        for l in json["libraries"].as_array().into_iter().flatten().filter(|l| allowed(&l["rules"])) {
            let name = str_of(l, "name")?;
            if !seen.insert(lib_key(name)) {
                continue;
            }
            let rel = l["downloads"]["artifact"]["path"].as_str().map(str::to_string).or_else(|| maven_path(name)).context("у библиотеки нет пути")?;
            classpath.push(safe_join(&libraries, &rel)?.to_string_lossy().into_owned());
        }
    }
    // как официальный лаунчер: клиентский jar лежит под именем версии загрузчика — на это имя
    // (`${version_name}.jar`) ссылаются аргументы загрузчика
    let client = client_jar(dir, id);
    if id != req.mc_version {
        std::fs::create_dir_all(client.parent().context("нет каталога")?)?;
        std::fs::copy(client_jar(dir, req.mc_version), &client).context("не удалось скопировать клиент")?;
    }
    classpath.push(client.to_string_lossy().into_owned());

    let sep = if cfg!(windows) { ";" } else { ":" };
    let natives = dir.join("natives").join(id);
    std::fs::create_dir_all(&natives)?;
    let index = vanilla["assetIndex"]["id"].as_str().unwrap_or("").to_string();
    let values = [
        ("natives_directory", natives.to_string_lossy().into_owned()),
        ("library_directory", libraries.to_string_lossy().into_owned()),
        ("classpath_separator", sep.to_string()),
        ("launcher_name", "void-launcher".to_string()),
        ("launcher_version", env!("CARGO_PKG_VERSION").to_string()),
        ("version_name", id.to_string()),
        ("version_type", vanilla["type"].as_str().unwrap_or("release").to_string()),
        ("assets_root", dir.join("assets").to_string_lossy().into_owned()),
        ("assets_index_name", index),
        // вход даёт Steam (мод SteamCraft), учётной записи Microsoft нет; ник подставляет запуск из профиля Steam
        ("auth_player_name", "${player_name}".to_string()),
        ("auth_uuid", "00000000000000000000000000000000".to_string()),
        ("auth_access_token", "0".to_string()),
        ("auth_xuid", "0".to_string()),
        ("clientid", "0".to_string()),
        ("user_type", "legacy".to_string()),
    ];
    // ${game_directory} → ${game_dir}: каталог игры подставит запуск
    let fill = |s: String| values.iter().fold(s.replace("${game_directory}", "${game_dir}"), |s, (k, v)| s.replace(&format!("${{{k}}}"), v));

    let collect = |key: &str| -> Vec<String> {
        let mut out = args_of(&vanilla["arguments"][key]);
        if let Some(c) = child {
            out.extend(args_of(&c["arguments"][key]));
        }
        out.into_iter().map(&fill).collect()
    };
    let mut jvm = collect("jvm");
    // classpath добавляет сам лаунчер
    if let Some(i) = jvm.iter().position(|a| a == "-cp") {
        jvm.drain(i..(i + 2).min(jvm.len()));
    }
    let main_class = child.and_then(|c| c["mainClass"].as_str()).or_else(|| vanilla["mainClass"].as_str()).context("нет mainClass")?.to_string();
    Ok(Profile { java: req.java_major, main_class, classpath, jvm_args: jvm, game_args: collect("game"), absolute_classpath: true })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::HashMap;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    fn serve(routes: Arc<Mutex<HashMap<String, Vec<u8>>>>) -> String {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        std::thread::spawn(move || {
            for s in l.incoming() {
                let mut s = s.unwrap();
                let mut buf = [0u8; 4096];
                let n = s.read(&mut buf).unwrap_or(0);
                let path = String::from_utf8_lossy(&buf[..n]).split_whitespace().nth(1).unwrap_or("").to_string();
                let body = routes.lock().unwrap().get(&path).cloned();
                let (code, body) = body.map(|b| (200, b)).unwrap_or((404, Vec::new()));
                let _ = write!(s, "HTTP/1.1 {code} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = s.write_all(&body);
            }
        });
        url
    }

    #[test]
    fn stop_interrupts_reading_and_running_process() {
        let stop = AtomicBool::new(false);
        let mut endless = std::io::repeat(1);
        let e = read_all(&mut endless, &stop, &mut |n| {
            if n > 500_000 {
                stop.store(true, Ordering::Relaxed)
            }
        })
        .unwrap_err();
        assert_eq!(e.to_string(), CANCELLED);

        let stop = Arc::new(AtomicBool::new(false));
        let s = stop.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(400));
            s.store(true, Ordering::Relaxed);
        });
        let mut cmd = std::process::Command::new(if cfg!(windows) { "ping" } else { "sleep" });
        cmd.args(if cfg!(windows) { &["-n", "60", "127.0.0.1"][..] } else { &["60"][..] });
        let t = std::time::Instant::now();
        assert_eq!(wait_cancellable(cmd, &stop).unwrap_err().to_string(), CANCELLED);
        assert!(t.elapsed().as_secs() < 10, "процесс не убит");
    }

    /// Отдаёт `ok` на любой адрес, кроме `/missing`, с задержкой, и считает одновременные запросы.
    fn slow_server() -> (String, Arc<AtomicUsize>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        let peak = Arc::new(AtomicUsize::new(0));
        let (now, max) = (Arc::new(AtomicUsize::new(0)), peak.clone());
        std::thread::spawn(move || {
            for s in l.incoming() {
                let (mut s, now, max) = (s.unwrap(), now.clone(), max.clone());
                std::thread::spawn(move || {
                    let mut buf = [0u8; 4096];
                    let n = s.read(&mut buf).unwrap_or(0);
                    let missing = String::from_utf8_lossy(&buf[..n]).starts_with("GET /missing");
                    max.fetch_max(now.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
                    std::thread::sleep(std::time::Duration::from_millis(100));
                    now.fetch_sub(1, Ordering::SeqCst);
                    let head = if missing { "404 Not Found\r\nContent-Length: 0" } else { "200 OK\r\nContent-Length: 2" };
                    let _ = write!(s, "HTTP/1.1 {head}\r\nConnection: close\r\n\r\n{}", if missing { "" } else { "ok" });
                });
            }
        });
        (url, peak)
    }

    #[test]
    fn downloads_in_parallel_and_reports_failure() {
        let (url, peak) = slow_server();
        let dir = std::env::temp_dir().join(format!("void-parallel-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let ep = Endpoints { version_manifest: String::new(), resources: String::new(), neoforge_maven: String::new(), mirror: None };
        let stop = AtomicBool::new(false);
        let net = Net { http: reqwest::blocking::Client::new(), ep: &ep, stop: &stop };
        let tasks = |name: &str| (0..40).map(|i| (dir.join(format!("{name}{i}")), Task::new(&format!("{url}/{name}"), &sha1_hex(b"ok"), None))).collect::<Vec<_>>();
        let mut seen = Vec::new();
        download_all(&net, tasks("file"), &mut |done, total| seen.push((done, total))).unwrap();
        assert_eq!(seen.len(), 40);
        assert_eq!(seen.last(), Some(&(40, 40)));
        assert_eq!(std::fs::read(dir.join("file39")).unwrap(), b"ok");
        assert!(peak.load(Ordering::SeqCst) > 4, "одновременных запросов: {}", peak.load(Ordering::SeqCst));
        let error = download_all(&net, tasks("missing"), &mut |_, _| {}).unwrap_err();
        assert!(format!("{error:#}").contains("/missing"), "{error:#}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn installs_and_merges_profile_and_falls_back_to_mirror() {
        let routes = Arc::new(Mutex::new(HashMap::new()));
        let url = serve(routes.clone());
        let asset = sha1_hex(b"sound");
        let index = json!({"objects": {"a.ogg": {"hash": asset, "size": 5}}}).to_string();
        let version = json!({
            "type": "release", "mainClass": "net.minecraft.client.main.Main",
            "assetIndex": {"id": "99", "url": format!("{url}/index"), "sha1": sha1_hex(index.as_bytes())},
            "downloads": {"client": {"url": format!("{url}/client"), "sha1": sha1_hex(b"client")}},
            "libraries": [
                {"name": "com.a:lib:1.0", "downloads": {"artifact": {"path": "com/a/lib/1.0/lib-1.0.jar", "url": format!("{url}/lib"), "sha1": sha1_hex(b"lib")}}},
                {"name": "com.a:other:1.0", "rules": [{"action": "allow", "os": {"name": "nope"}}], "downloads": {"artifact": {"path": "x.jar", "url": format!("{url}/none"), "sha1": "0"}}}
            ],
            "arguments": {"jvm": ["-Djava.library.path=${natives_directory}", "-cp", "${classpath}"], "game": ["--gameDir", "${game_directory}", "--username", "${auth_player_name}", {"rules": [{"action": "allow", "features": {"is_demo_user": true}}], "value": "--demo"}]}
        })
        .to_string();
        {
            let mut r = routes.lock().unwrap();
            r.insert("/manifest".into(), json!({"versions": [{"id": "1.0", "url": format!("{url}/version"), "sha1": sha1_hex(version.as_bytes())}]}).to_string().into_bytes());
            r.insert("/version".into(), version.clone().into_bytes());
            r.insert("/index".into(), index.into_bytes());
            r.insert("/client".into(), b"client".to_vec());
            // библиотека отдаётся только зеркалом
            let q: String = url::form_urlencoded::byte_serialize(format!("{url}/lib").as_bytes()).collect();
            r.insert(format!("/mirror?url={q}"), b"lib".to_vec());
            r.insert(format!("/res/{}/{asset}", &asset[..2]), b"sound".to_vec());
            r.insert("/maven/net/neoforged/neoforge/2.0/neoforge-2.0-installer.jar".into(), b"installer".to_vec());
            r.insert("/maven/net/neoforged/neoforge/2.0/neoforge-2.0-installer.jar.sha1".into(), sha1_hex(b"installer").into_bytes());
        }
        let ep = Endpoints { version_manifest: format!("{url}/manifest"), resources: format!("{url}/res"), neoforge_maven: format!("{url}/maven"), mirror: Some(format!("{url}/mirror")) };
        let dir = std::env::temp_dir().join(format!("void-mc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let fake = |jar: &Path, dir: &Path| -> Result<()> {
            assert_eq!(std::fs::read(jar)?, b"installer");
            let v = json!({"inheritsFrom": "1.0", "mainClass": "cpw.Main", "libraries": [{"name": "com.a:lib:2.0"}], "arguments": {"jvm": ["-DlibDir=${library_directory}"], "game": ["--launchTarget", "neo"]}});
            write(&version_json(dir, "neoforge-2.0"), v.to_string().as_bytes())
        };
        let req = Request { mc_version: "1.0", loader: "neoforge", loader_version: "2.0", java_major: 25 };
        let stop = AtomicBool::new(false);
        let p = prepare(&dir, &req, &ep, &stop, &fake, &mut |_, _| {}).unwrap();
        assert_eq!(p.main_class, "cpw.Main");
        assert_eq!(p.classpath.len(), 2, "версия загрузчика вытесняет ванильную: {:?}", p.classpath);
        assert!(p.classpath[0].ends_with("lib-2.0.jar") && p.classpath[1].ends_with("neoforge-2.0.jar"));
        assert!(!p.jvm_args.iter().any(|a| a == "-cp" || a.contains("${classpath}")));
        assert!(p.game_args.contains(&"${game_dir}".to_string()) && p.game_args.contains(&"neo".to_string()));
        assert!(!p.game_args.contains(&"--demo".to_string()));
        assert_eq!(std::fs::read(dir.join("libraries/com/a/lib/1.0/lib-1.0.jar")).unwrap(), b"lib");

        // подменённый файл восстанавливается, отмена останавливает
        std::fs::write(client_jar(&dir, "1.0"), "hacked").unwrap();
        prepare(&dir, &req, &ep, &stop, &fake, &mut |_, _| {}).unwrap();
        assert_eq!(std::fs::read(client_jar(&dir, "1.0")).unwrap(), b"client");
        // прерванная установка загрузчика повторяется, а не считается готовой
        std::fs::remove_file(version_json(&dir, "neoforge-2.0")).unwrap();
        let broken = |_: &Path, d: &Path| -> Result<()> {
            write(&version_json(d, "neoforge-2.0"), b"{}")?;
            bail!(CANCELLED)
        };
        assert!(prepare(&dir, &req, &ep, &stop, &broken, &mut |_, _| {}).is_err());
        assert_eq!(prepare(&dir, &req, &ep, &stop, &fake, &mut |_, _| {}).unwrap().main_class, "cpw.Main");
        stop.store(true, Ordering::Relaxed);
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(prepare(&dir, &req, &ep, &stop, &fake, &mut |_, _| {}).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
