//! Settings, to-dos and calendar addresses, kept in %APPDATA%\Tunepaper.
use crate::playlists::Playlist;
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Map, Value};
use std::{fs, path::PathBuf, time::SystemTime};
use windows::Win32::{Foundation::{LocalFree, HLOCAL}, Security::Cryptography::*};

#[derive(Clone, Debug, PartialEq)]
pub struct Feed {
    pub id: String,
    pub url: String,
    pub name: String,
    pub color: String,
    pub hidden: bool,
}
pub struct Store {
    dir: PathBuf,
    values: Map<String, Value>,
}

fn folder(var: &str) -> PathBuf {
    PathBuf::from(std::env::var_os(var).unwrap_or_default()).join("Tunepaper")
}
/// Browser data that can be made again.
pub fn cache_folder() -> PathBuf {
    folder("LOCALAPPDATA").join("WebView2")
}

impl Store {
    pub fn open() -> Store {
        let dir = folder("APPDATA");
        fs::create_dir_all(&dir).ok();
        let values = read(&dir.join("settings.json")).and_then(|v| v.as_object().cloned()).unwrap_or_default();
        Store { dir, values }
    }
    pub fn text(&self, key: &str, default: &'static str) -> &str {
        self.values.get(key).and_then(Value::as_str).unwrap_or(default)
    }
    pub fn flag(&self, key: &str) -> bool {
        self.values.get(key).and_then(Value::as_bool).unwrap_or(false)
    }
    pub fn has(&self, key: &str, item: &str) -> bool {
        self.values.get(key).and_then(Value::as_array).is_some_and(|a| a.iter().any(|v| v == item))
    }
    pub fn set(&mut self, key: &str, v: Value) {
        self.values.insert(key.into(), v);
        write(&self.dir.join("settings.json"), &Value::Object(self.values.clone()));
    }
    /// Adds the item to a list, or removes it if it is there.
    pub fn toggle(&mut self, key: &str, item: &str) {
        let mut a = self.values.get(key).and_then(Value::as_array).cloned().unwrap_or_default();
        let n = a.len();
        a.retain(|v| v != item);
        if a.len() == n {
            a.push(item.into());
        }
        self.set(key, a.into());
    }

    pub fn todos(&self) -> Value {
        read(&self.dir.join("todos.json")).filter(Value::is_array).unwrap_or_else(|| json!([]))
    }
    pub fn save_todos(&self, v: &Value) {
        write(&self.dir.join("todos.json"), v);
    }
    pub fn playlists(&self) -> Vec<Playlist> {
        read(&self.dir.join("playlists.json")).and_then(|v| Some(v.as_array()?.iter().filter_map(Playlist::from_json).collect())).unwrap_or_default()
    }
    pub fn save_playlists(&self, v: &Value) {
        write(&self.dir.join("playlists.json"), v);
    }
    pub fn cover(&self) -> Option<Vec<u8>> {
        fs::read(self.dir.join("cover.png")).ok()
    }
    pub fn save_cover(&mut self, png: &[u8], key: &str) {
        if fs::write(self.dir.join("cover.png"), png).is_ok() {
            self.set("coverKey", key.into());
        }
    }

    pub fn feeds(&self) -> Vec<Feed> {
        let list = self.values.get("feeds").and_then(Value::as_array).cloned().unwrap_or_default();
        list.iter().filter_map(|f| {
            let s = |k: &str| f[k].as_str().unwrap_or("").to_string();
            let url = String::from_utf8(protect(&STANDARD.decode(s("address")).ok()?, false)?).ok()?;
            Some(Feed { id: s("id"), url, name: s("name"), color: s("color"), hidden: f["hidden"] == true })
        }).collect()
    }
    pub fn save_feeds(&mut self, feeds: &[Feed]) {
        let v: Vec<Value> = feeds.iter().filter_map(|f| {
            Some(json!({"id": f.id, "address": STANDARD.encode(protect(f.url.as_bytes(), true)?), "name": f.name, "color": f.color, "hidden": f.hidden}))
        }).collect();
        self.set("feeds", v.into());
    }
}
fn read(p: &PathBuf) -> Option<Value> {
    let b = fs::read(p).ok()?;
    match serde_json::from_slice(&b) {
        Ok(v) => Some(v),
        Err(_) => {
            // Keep an unreadable file next to the new one instead of overwriting it.
            let t = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs());
            fs::rename(p, p.with_extension(format!("broken-{t}.json"))).ok();
            None
        }
    }
}
/// Writes a new file first, so a crash never leaves half a file.
fn write(p: &PathBuf, v: &Value) {
    let new = p.with_extension("new");
    if serde_json::to_vec_pretty(v).is_ok_and(|b| fs::write(&new, b).is_ok()) {
        fs::rename(&new, p).ok();
    }
}
/// Encrypts or decrypts with a key that Windows ties to this user account.
fn protect(data: &[u8], on: bool) -> Option<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe {
        if on {
            CryptProtectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out).ok()?;
        } else {
            CryptUnprotectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out).ok()?;
        }
        let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(out.pbData as _)));
        Some(v)
    }
}
