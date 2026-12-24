//! Обновление настроек, которые игрок может менять, по строкам: трёхстороннее слияние «прежняя версия сборки —
//! файл игрока — новая версия». JSON и TOML сливаются по ключам, `options.txt` и `.properties` — по строкам.
//!
//! Что изменила только сборка, приезжает игроку; что изменил игрок, остаётся его. Изменили оба — остаётся
//! значение игрока, а имя ключа попадает в список конфликтов. Ключи из замков всегда берутся из сборки.

use std::collections::{HashMap, HashSet};

#[derive(Debug, PartialEq)]
pub struct Merged {
    pub text: String,
    /// Ключи, которые поменяли и игрок, и сборка.
    pub conflicts: Vec<String>,
}

pub fn mergeable(path: &str) -> bool {
    let p = path.to_ascii_lowercase();
    p.ends_with(".json") || p.ends_with(".toml") || p.ends_with(".properties") || p == "options.txt" || p.ends_with("/options.txt")
}

#[derive(Debug, PartialEq)]
enum Take {
    Ours,
    Theirs,
    Conflict,
}

/// `base`: `None` — прежней версии нет вовсе, `Some(None)` — в ней не было этого ключа.
fn decide<T: PartialEq>(base: Option<Option<&T>>, ours: Option<&T>, theirs: Option<&T>, locked: bool) -> Take {
    if ours == theirs {
        return Take::Ours;
    }
    if locked && theirs.is_some() {
        return Take::Theirs;
    }
    match base {
        // без прежней версии не узнать, что менял игрок: его значения остаются, недостающее добавляется
        None => if ours.is_none() { Take::Theirs } else { Take::Ours },
        Some(base) if theirs == base => Take::Ours,
        Some(base) if ours == base => Take::Theirs,
        Some(_) => Take::Conflict,
    }
}

struct Ctx<'a> {
    locked: &'a HashSet<String>,
    conflicts: Vec<String>,
    changed: bool,
}

/// Сливает файл. `None` — файл игрока или сборки не разобрать: тогда его не трогают.
/// Если брать из сборки нечего, возвращается текст игрока байт в байт.
pub fn merge(path: &str, base: Option<&str>, ours: &str, theirs: &str, locked: &HashSet<String>) -> Option<Merged> {
    let mut ctx = Ctx { locked, conflicts: Vec::new(), changed: false };
    let p = path.to_ascii_lowercase();
    let bom = |s: &'_ str| s.trim_start_matches('\u{feff}').to_string();
    let (ours_text, theirs_text, base_text) = (bom(ours), bom(theirs), base.map(bom));
    let text = if p.ends_with(".json") {
        json(base_text.as_deref(), &ours_text, &theirs_text, &mut ctx)?
    } else if p.ends_with(".toml") {
        toml(base_text.as_deref(), &ours_text, &theirs_text, &mut ctx)?
    } else {
        lines(base_text.as_deref(), &ours_text, &theirs_text, if p.ends_with(".properties") { '=' } else { ':' }, &mut ctx)
    };
    ctx.conflicts.sort();
    Some(Merged { text: if ctx.changed { text } else { ours.to_string() }, conflicts: ctx.conflicts })
}

impl Ctx<'_> {
    /// Под замком сам ключ или то, что сборка держит внутри него: раздел, удалённый игроком, возвращается.
    fn holds(&self, path: &str, exists: impl Fn(&str) -> bool) -> bool {
        self.locked.contains(path) || self.locked.iter().any(|k| k.strip_prefix(path).and_then(|r| r.strip_prefix('.')).is_some_and(&exists))
    }
}

fn join(at: &str, key: &str) -> String {
    if at.is_empty() { key.to_string() } else { format!("{at}.{key}") }
}

use serde_json::{Map, Value};

fn json(base: Option<&str>, ours: &str, theirs: &str, ctx: &mut Ctx) -> Option<String> {
    let parse = |s: &str| match serde_json::from_str::<Value>(s) {
        Ok(Value::Object(m)) => Some(m),
        _ => None,
    };
    let mut ours = parse(ours)?;
    let theirs = parse(theirs)?;
    let base = base.and_then(parse);
    json_table(base.as_ref(), &mut ours, &theirs, "", ctx);
    Some(serde_json::to_string_pretty(&ours).ok()? + "\n")
}

fn json_table(base: Option<&Map<String, Value>>, ours: &mut Map<String, Value>, theirs: &Map<String, Value>, at: &str, ctx: &mut Ctx) {
    let mut keys: Vec<String> = ours.keys().cloned().collect();
    keys.extend(theirs.keys().filter(|k| !ours.contains_key(*k)).cloned());
    for key in keys {
        let path = join(at, &key);
        let theirs = theirs.get(&key);
        let before = base.map(|b| b.get(&key));
        if let (Some(Value::Object(o)), Some(Value::Object(t))) = (ours.get_mut(&key), theirs) {
            let inner = match before {
                Some(Some(Value::Object(b))) => Some(b),
                _ => None,
            };
            json_table(inner, o, t, &path, ctx);
            continue;
        }
        let held = ctx.holds(&path, |rest| theirs.is_some_and(|t| rest.split('.').try_fold(t, |v, k| v.get(k)).is_some()));
        match decide(before, ours.get(&key), theirs, held) {
            Take::Ours => {}
            Take::Conflict => ctx.conflicts.push(path),
            Take::Theirs => {
                ctx.changed = true;
                match theirs {
                    Some(v) => {
                        ours.insert(key, v.clone());
                    }
                    None => {
                        ours.remove(&key);
                    }
                }
            }
        }
    }
}

use toml_edit::{DocumentMut, Item, TableLike};

fn toml(base: Option<&str>, ours: &str, theirs: &str, ctx: &mut Ctx) -> Option<String> {
    let mut mine: DocumentMut = ours.parse().ok()?;
    let theirs: DocumentMut = theirs.parse().ok()?;
    let base: Option<DocumentMut> = base.and_then(|b| b.parse().ok());
    toml_table(base.as_ref().map(|b| b.as_table() as &dyn TableLike), mine.as_table_mut(), theirs.as_table(), "", ctx);
    let text = mine.to_string();
    Some(if ours.contains("\r\n") { text.replace("\r\n", "\n").replace('\n', "\r\n") } else { text })
}

/// Значение без пробелов и комментариев вокруг: только так их можно сравнивать.
fn plain(item: &Item) -> String {
    match item {
        Item::Value(v) => v.clone().decorated("", "").to_string(),
        other => other.to_string().trim().to_string(),
    }
}

fn toml_table(base: Option<&dyn TableLike>, ours: &mut dyn TableLike, theirs: &dyn TableLike, at: &str, ctx: &mut Ctx) {
    let mut keys: Vec<String> = ours.iter().map(|(k, _)| k.to_string()).collect();
    keys.extend(theirs.iter().map(|(k, _)| k.to_string()).filter(|k| !ours.contains_key(k)));
    for key in keys {
        let path = join(at, &key);
        let theirs_item = theirs.get(&key);
        let base_item = base.and_then(|b| b.get(&key));
        if let Some(t) = theirs_item.and_then(Item::as_table_like) {
            if let Some(o) = ours.get_mut(&key).and_then(Item::as_table_like_mut) {
                toml_table(base_item.and_then(Item::as_table_like), o, t, &path, ctx);
                continue;
            }
        }
        let before = base.map(|_| base_item.map(plain));
        let mine = ours.get(&key).map(plain);
        let new = theirs_item.map(plain);
        let held = ctx.holds(&path, |rest| theirs_item.is_some_and(|t| rest.split('.').try_fold(t, |v, k| v.get(k)).is_some()));
        match decide(before.as_ref().map(Option::as_ref), mine.as_ref(), new.as_ref(), held) {
            Take::Ours => {}
            Take::Conflict => ctx.conflicts.push(path),
            Take::Theirs => {
                ctx.changed = true;
                match theirs_item {
                    Some(item) => match (ours.get_mut(&key), item) {
                        // комментарий над строкой и хвост за значением остаются как у игрока
                        (Some(Item::Value(old)), Item::Value(v)) => {
                            let decor = old.decor().clone();
                            *old = v.clone();
                            *old.decor_mut() = decor;
                        }
                        (Some(old), item) => *old = item.clone(),
                        (None, item) => {
                            ours.insert(&key, item.clone());
                            if let (Some(mut k), Some((source, _))) = (ours.key_mut(&key), theirs.get_key_value(&key)) {
                                *k.leaf_decor_mut() = source.leaf_decor().clone();
                            }
                        }
                    },
                    None => {
                        ours.remove(&key);
                    }
                }
            }
        }
    }
}

fn lines(base: Option<&str>, ours: &str, theirs: &str, sep: char, ctx: &mut Ctx) -> String {
    fn pair(line: &str, sep: char) -> Option<(&str, &str)> {
        if line.starts_with('#') {
            return None;
        }
        line.split_once(sep).map(|(k, v)| (k.trim(), v))
    }
    let map = |s: &str| -> HashMap<String, String> { s.lines().filter_map(|l| pair(l, sep)).map(|(k, v)| (k.to_string(), v.to_string())).collect() };
    let (base, theirs_map) = (base.map(map), map(theirs));
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let take = |key: &str, mine: Option<&str>, ctx: &mut Ctx| {
        let before = base.as_ref().map(|b| b.get(key));
        let mine = mine.map(str::to_string);
        let t = decide(before, mine.as_ref(), theirs_map.get(key), ctx.locked.contains(key));
        if t == Take::Conflict {
            ctx.conflicts.push(key.to_string());
        }
        ctx.changed |= t == Take::Theirs;
        t == Take::Theirs
    };
    for line in ours.lines() {
        match pair(line, sep) {
            Some((key, value)) => {
                seen.insert(key.to_string());
                if !take(key, Some(value), ctx) {
                    out.push(line.to_string());
                } else if let Some(v) = theirs_map.get(key) {
                    out.push(format!("{key}{sep}{v}"));
                }
            }
            None => out.push(line.to_string()),
        }
    }
    for line in theirs.lines() {
        let Some((key, _)) = pair(line, sep) else { continue };
        if seen.insert(key.to_string()) && take(key, None, ctx) {
            out.push(line.to_string());
        }
    }
    let nl = if ours.contains("\r\n") { "\r\n" } else { "\n" };
    out.join(nl) + nl
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(path: &str, base: Option<&str>, ours: &str, theirs: &str, locked: &[&str]) -> Merged {
        merge(path, base, ours, theirs, &locked.iter().map(|s| s.to_string()).collect()).unwrap()
    }

    #[test]
    fn options_merge_by_line() {
        let base = "a:1\nb:1\nc:1\ngone:1\n";
        let ours = "a:2\nb:1\nc:2\ngone:1\nmine:5\n";
        let theirs = "a:1\nb:3\nc:3\nnew:7\n";
        let m = run("options.txt", Some(base), ours, theirs, &[]);
        assert_eq!(m.text, "a:2\nb:3\nc:2\nmine:5\nnew:7\n");
        assert_eq!(m.conflicts, vec!["c"]);
        // повторный запуск с новой базой ничего не меняет
        assert_eq!(run("options.txt", Some(theirs), &m.text, theirs, &[]).text, m.text);
    }

    #[test]
    fn without_base_player_values_stay_and_missing_keys_arrive() {
        let m = run("options.txt", None, "a:2\n", "a:1\nb:1\n", &[]);
        assert_eq!(m.text, "a:2\nb:1\n");
        assert!(m.conflicts.is_empty());
    }

    #[test]
    fn locked_key_is_always_from_the_build() {
        let m = run("options.txt", Some("a:1\nb:1\n"), "a:2\nb:2\n", "a:1\nb:1\n", &["a"]);
        assert_eq!(m.text, "a:1\nb:2\n");
    }

    #[test]
    fn untouched_file_is_returned_byte_for_byte() {
        let ours = "{ \"a\":2 }";
        assert_eq!(run("c.json", Some("{\"a\":1}"), ours, "{\"a\":1}", &[]).text, ours);
    }

    #[test]
    fn json_merges_nested_keys_and_keeps_order() {
        let m = run("c.json", Some(r#"{"z":{"x":1,"y":1},"a":1}"#), r#"{"z":{"x":2,"y":1},"a":1}"#, r#"{"z":{"x":1,"y":9},"a":1,"n":true}"#, &[]);
        let v: Value = serde_json::from_str(&m.text).unwrap();
        assert_eq!(v["z"]["x"], 2);
        assert_eq!(v["z"]["y"], 9);
        assert_eq!(v["n"], true);
        assert!(m.text.find("\"z\"").unwrap() < m.text.find("\"a\"").unwrap(), "порядок ключей игрока");
    }

    #[test]
    fn toml_keeps_comments_and_respects_locks() {
        let base = "[g]\n# radius\nr = 1\nlimit = 10\n";
        let ours = "[g]\n# radius\nr = 5 # mine\nlimit = 99\n";
        let theirs = "[g]\n# radius\nr = 1\nlimit = 20\n\n[h]\nk = \"v\"\n";
        let m = run("config/c.toml", Some(base), ours, theirs, &["g.limit"]);
        assert!(m.text.contains("# radius\nr = 5 # mine\n"), "{}", m.text);
        assert!(m.text.contains("limit = 20") && m.text.contains("k = \"v\""), "{}", m.text);
    }

    #[test]
    fn deleted_section_with_a_locked_key_returns() {
        let base = "{\"a\":{\"b\":1}}";
        let m = run("c.json", Some(base), "{}", base, &["a.b"]);
        assert_eq!(serde_json::from_str::<Value>(&m.text).unwrap()["a"]["b"], 1);
        let m = run("c.toml", Some("[a]\nb = 1\n"), "x = 0\n", "[a]\nb = 1\n", &["a.b"]);
        assert!(m.text.contains("b = 1"), "{}", m.text);
        assert_eq!(run("c.json", Some(base), "{}", base, &["a.zz"]).text, "{}");
    }

    #[test]
    fn broken_files_are_left_alone() {
        assert!(merge("c.json", None, "{oops", "{}", &HashSet::new()).is_none());
        assert!(merge("c.toml", None, "a = 1", "= =", &HashSet::new()).is_none());
    }
}
