//! VIctory Launcher: a game library that shows each game's own art (the Xbox
//! package's splash and logos, named in its MicrosoftGame.Config) and starts it
//! with VIctory through `scripts/start-amd.ps1`, with the same options as
//! `Launcher.cmd` and the in-game F1 menu (all three share
//! `%LOCALAPPDATA%\victory-belobug\victory-settings.txt` and `launcher.json`).
//! Nothing is relinked or converted: the game folder is read as it is.

#![windows_subsystem = "windows"]

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::WindowBuilder;
use wry::WebViewBuilder;
use wry::http::{Request, Response, header};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const PAGE: &str = include_str!("../ui/index.html");

/// Where VIctory's tree is: an ancestor of this program, or of the working
/// folder, that holds `scripts/start-amd.ps1` (or `VICTORY_ROOT`).
fn root() -> PathBuf {
    if let Some(r) = std::env::var_os("VICTORY_ROOT") {
        return PathBuf::from(r);
    }
    let mut starts = vec![];
    if let Ok(exe) = std::env::current_exe() {
        starts.push(exe);
    }
    if let Ok(cwd) = std::env::current_dir() {
        starts.push(cwd);
    }
    for start in starts {
        for dir in start.ancestors() {
            if dir.join("scripts").join("start-amd.ps1").is_file() {
                return dir.to_path_buf();
            }
        }
    }
    PathBuf::from(".")
}

fn data_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    base.join("victory-belobug")
}

/// `game_dir` in victory.toml.
fn configured_game_dir(root: &Path) -> Option<String> {
    let text = std::fs::read_to_string(root.join("victory.toml")).ok()?;
    for line in text.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("game_dir") {
            let rest = rest.trim_start().strip_prefix('=')?.trim();
            return Some(rest.trim_matches(|c| c == '"' || c == '\'').to_string());
        }
    }
    None
}

fn games_file() -> PathBuf {
    data_dir().join("launcher-games.json")
}

/// Folders full of games: each is scanned one level down for game folders.
fn libraries_file() -> PathBuf {
    data_dir().join("launcher-libraries.json")
}

/// When each game was last started (folder -> seconds since 1970).
fn recent_file() -> PathBuf {
    data_dir().join("launcher-recent.json")
}

fn read_list(path: &Path) -> Vec<String> {
    std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn write_list(path: &Path, list: &[String]) -> bool {
    let _ = std::fs::create_dir_all(data_dir());
    std::fs::write(path, serde_json::to_string_pretty(list).unwrap_or_default()).is_ok()
}

fn recent() -> BTreeMap<String, u64> {
    std::fs::read_to_string(recent_file()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn note_played(dir: &str) {
    let mut r = recent();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    r.insert(dir.to_ascii_lowercase(), now);
    let _ = std::fs::create_dir_all(data_dir());
    let _ = std::fs::write(recent_file(), serde_json::to_string_pretty(&r).unwrap_or_default());
}

/// Whether a folder holds a game VIctory can start (a `game_*.exe` in it).
fn holds_game(dir: &Path) -> bool {
    std::fs::read_dir(dir).is_ok_and(|entries| {
        entries.filter_map(Result::ok).any(|e| {
            let n = e.file_name().to_string_lossy().to_ascii_lowercase();
            n.starts_with("game_") && n.ends_with(".exe") && e.path().is_file()
        })
    })
}

/// The game folders one level under a library folder (and the folder itself
/// if it is a game), sorted by name.
fn scan_library(library: &str) -> Vec<String> {
    let root = Path::new(library);
    let mut found = vec![];
    if holds_game(root) {
        found.push(library.to_string());
    }
    if let Ok(entries) = std::fs::read_dir(root) {
        let mut subs: Vec<PathBuf> = entries.filter_map(Result::ok).map(|e| e.path()).filter(|p| p.is_dir()).collect();
        subs.sort();
        for sub in subs {
            if holds_game(&sub) {
                found.push(sub.display().to_string());
            }
        }
    }
    found
}

/// Every game: victory.toml's, the ones added one by one, then each library's.
/// Returns (folder, where it came from: "configured", "added" or the library).
fn game_entries(root: &Path) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = vec![];
    let mut push = |dir: String, from: String| {
        if !out.iter().any(|(d, _)| d.eq_ignore_ascii_case(&dir)) {
            out.push((dir, from));
        }
    };
    if let Some(d) = configured_game_dir(root) {
        push(d, "configured".into());
    }
    for d in read_list(&games_file()) {
        push(d, "added".into());
    }
    for library in read_list(&libraries_file()) {
        for d in scan_library(&library) {
            push(d, library.clone());
        }
    }
    out
}

fn game_dirs(root: &Path) -> Vec<String> {
    game_entries(root).into_iter().map(|(d, _)| d).collect()
}

/// An attribute's value in MicrosoftGame.Config (a small XML file).
fn attribute(xml: &str, name: &str) -> Option<String> {
    let key = format!("{name}=\"");
    let at = xml.find(&key)? + key.len();
    let end = xml[at..].find('"')?;
    Some(xml[at..at + end].to_string())
}

fn game_info(index: usize, dir: &str) -> Value {
    let path = Path::new(dir);
    let config = std::fs::read_to_string(path.join("MicrosoftGame.Config")).unwrap_or_default();
    let exe = std::fs::read_dir(path).ok().and_then(|entries| {
        entries.filter_map(Result::ok).map(|e| e.file_name().to_string_lossy().to_string()).find(|n| {
            let l = n.to_ascii_lowercase();
            l.starts_with("game_") && l.ends_with(".exe")
        })
    });
    let name = attribute(&config, "DefaultDisplayName").unwrap_or_else(|| {
        path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| dir.to_string())
    });
    let art = |key: &str| attribute(&config, key).map(|f| format!("http://app.localhost/art/{index}/{f}"));
    json!({
        "index": index,
        "dir": dir,
        "name": name,
        "publisher": attribute(&config, "PublisherDisplayName").unwrap_or_default(),
        // The package's own version, in its Identity tag (not another tag's `Version`).
        "version": config.find("<Identity").and_then(|at| attribute(&config[at..], "Version")).unwrap_or_default(),
        "description": attribute(&config, "Description").unwrap_or_default(),
        "background": attribute(&config, "BackgroundColor").unwrap_or_else(|| "#000000".into()),
        "splash": art("SplashScreenImage"),
        "logo": art("Square480x480Logo").or_else(|| art("Square150x150Logo")),
        "store": art("StoreLogo"),
        "exe": exe,
        "found": path.is_dir(),
    })
}

/// The launcher's options, as `scripts\menu-amd.ps1` keeps them (`launcher.json`),
/// with what the F1 menu saved in `victory-settings.txt` over them.
fn options() -> Value {
    let mut o = json!({
        "Console": "series-s", "RayTracing": false, "Output": "1080p", "RenderScale": "default",
        "Fsr": "off", "FrameGen": false, "FsrVersion": "4", "Relay": true, "Build": false, "Logging": false, "F1Menu": true, "ModMenu": false, "Rebar": false
    });
    if let Some(saved) =
        std::fs::read_to_string(data_dir().join("launcher.json")).ok().and_then(|t| serde_json::from_str::<Value>(t.trim_start_matches('\u{feff}')).ok())
    {
        if let (Some(target), Some(from)) = (o.as_object_mut(), saved.as_object()) {
            for (k, v) in from {
                target.insert(k.clone(), v.clone());
            }
        }
    }
    let s = read_settings();
    let get = |k: &str| s.get(k).cloned();
    if let Some(v) = get("VICTORY_MENU_CONSOLE").filter(|v| v == "series-x" || v == "series-s") {
        o["Console"] = json!(v);
    }
    if let Some(v) = get("VICTORY_MENU_RT") {
        o["RayTracing"] = json!(v != "0");
    }
    if let Some(v) = get("VICTORY_MENU_RELAY") {
        o["Relay"] = json!(v != "0");
    }
    if let Some(v) = get("VICTORY_MENU_OUTPUT").filter(|v| v == "1080p" || v == "1440p") {
        o["Output"] = json!(v);
    }
    if let Some(v) = get("VICTORY_MENU_SCALE").filter(|v| !v.is_empty()) {
        o["RenderScale"] = json!(v);
    }
    if let Some(v) = get("VICTORY_FSR_4K") {
        o["Fsr"] = json!(if ["quality", "balanced", "performance", "ultra"].contains(&v.as_str()) { v } else { "off".into() });
    }
    if let Some(v) = get("VICTORY_FSR_FRAMEGEN") {
        o["FrameGen"] = json!(v == "1");
    }
    if let Some(v) = get("VICTORY_FSR_PROVIDER") {
        o["FsrVersion"] = json!(if v == "3" { "3.1" } else { "4" });
    }
    o
}

fn settings_file() -> PathBuf {
    data_dir().join("victory-settings.txt")
}

fn read_settings() -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    if let Ok(text) = std::fs::read_to_string(settings_file()) {
        for line in text.lines() {
            let line = line.trim();
            if line.starts_with("VICTORY_") {
                if let Some((k, v)) = line.split_once('=') {
                    out.insert(k.trim().to_string(), v.trim().to_string());
                }
            }
        }
    }
    out
}

/// Saves the options where `menu-amd.ps1` and the F1 menu read them; other
/// lines of the settings file are kept.
fn save_options(o: &Value) -> std::io::Result<()> {
    std::fs::create_dir_all(data_dir())?;
    std::fs::write(data_dir().join("launcher.json"), serde_json::to_string_pretty(o)?)?;
    let mut s = read_settings();
    let str_of = |k: &str| o[k].as_str().unwrap_or_default().to_string();
    let on = |k: &str| o[k].as_bool().unwrap_or(false);
    s.insert("VICTORY_MENU_CONSOLE".into(), str_of("Console"));
    s.insert("VICTORY_MENU_RT".into(), if on("RayTracing") { "1" } else { "0" }.into());
    s.insert("VICTORY_MENU_OUTPUT".into(), str_of("Output"));
    s.insert("VICTORY_MENU_SCALE".into(), str_of("RenderScale"));
    s.insert("VICTORY_MENU_RELAY".into(), if on("Relay") { "1" } else { "0" }.into());
    let fsr = str_of("Fsr");
    s.insert("VICTORY_FSR_4K".into(), if fsr == "off" { String::new() } else { fsr });
    s.insert("VICTORY_FSR_FRAMEGEN".into(), if on("FrameGen") { "1".to_string() } else { String::new() });
    s.insert("VICTORY_FSR_PROVIDER".into(), if str_of("FsrVersion") == "3.1" { "3" } else { "" }.into());
    let mut text = String::from("# Saved by the F1 menu and Launcher.cmd; applied over the presets at every start (an empty value: unset).\r\n");
    for (k, v) in s {
        text.push_str(&format!("{k}={v}\r\n"));
    }
    std::fs::write(settings_file(), text)
}

/// `-More`, as `menu-amd.ps1`'s Get-More makes it.
fn more(o: &Value) -> String {
    let mut parts = vec![];
    let console = o["Console"].as_str().unwrap_or("series-s");
    let output = o["Output"].as_str().unwrap_or("1080p");
    if console == "series-x" || output != "1080p" {
        parts.push(format!("VICTORY_OUTPUT='{}'", if output == "1440p" { "2560x1440" } else { "1920x1080" }));
    }
    let scale = o["RenderScale"].as_str().unwrap_or("default");
    if console == "series-x" && o["Fsr"].as_str() == Some("off") && scale != "default" {
        parts.push(format!("VICTORY_RENDER_SCALE='{scale}'"));
    }
    if o["Logging"].as_bool() == Some(true) {
        parts.push("VICTORY_LOG='info'".into());
    }
    // The in-game F1 settings menu off: F1 does nothing in the game.
    if o["F1Menu"].as_bool() == Some(false) {
        parts.push("VICTORY_MENU='0'".into());
    }
    // The mod menu DLL (gta6master) injected once the game is in gameplay (scripts\mod-menu.ps1).
    // ReBAR memory and the upload switches without ray tracing (off by default; scripts\play-amd.ps1).
    if o["Rebar"].as_bool() == Some(true) {
        parts.push("VICTORY_REBAR_SET='1'".into());
    }
    if o["ModMenu"].as_bool() == Some(true) {
        parts.push("VICTORY_MOD_MENU='1'".into());
    }
    format!("@{{{}}}", parts.join(";"))
}

/// Starts `scripts\start-amd.ps1` for the game in `dir` (hidden; it keeps its own log).
fn start(root: &Path, dir: &str, o: &Value, prepare: bool) -> Result<(), String> {
    save_options(o).map_err(|e| e.to_string())?;
    let script = root.join("scripts").join("start-amd.ps1");
    let mut command = format!(
        "& '{}' -Console {} -NoRayTracing:${} -NoRelay:${} -Build:${} -More {}",
        script.display(),
        o["Console"].as_str().unwrap_or("series-s"),
        !o["RayTracing"].as_bool().unwrap_or(false),
        !o["Relay"].as_bool().unwrap_or(true),
        o["Build"].as_bool().unwrap_or(false),
        more(o)
    );
    if prepare {
        command.push_str(" -Prepare");
    }
    Command::new("powershell.exe")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &command])
        .current_dir(root)
        .env("VICTORY_GAME_DIR", dir)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// VIctory's process and its window's title (which carries the frame rate).
fn running() -> Value {
    use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible};
    let mut pid = 0u32;
    // SAFETY: a snapshot walked with a correctly sized entry, then closed.
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(snap, &mut entry) != 0;
        while more {
            let len = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(entry.szExeFile.len());
            if String::from_utf16_lossy(&entry.szExeFile[..len]).eq_ignore_ascii_case("victory.exe") {
                pid = entry.th32ProcessID;
                break;
            }
            more = Process32NextW(snap, &mut entry) != 0;
        }
        windows_sys::Win32::Foundation::CloseHandle(snap);
    }
    if pid == 0 {
        return json!({ "running": false });
    }
    struct Find {
        pid: u32,
        title: String,
    }
    unsafe extern "system" fn each(hwnd: HWND, data: LPARAM) -> BOOL {
        // SAFETY: `data` is the `Find` passed below, alive for the call.
        let find = unsafe { &mut *(data as *mut Find) };
        let mut owner = 0u32;
        // SAFETY: plain queries on a window handle the system handed us.
        unsafe {
            GetWindowThreadProcessId(hwnd, &mut owner);
            if owner == find.pid && IsWindowVisible(hwnd) != 0 {
                let mut text = [0u16; 256];
                let n = GetWindowTextW(hwnd, text.as_mut_ptr(), 256);
                if n > 0 {
                    find.title = String::from_utf16_lossy(&text[..n as usize]);
                    return 0;
                }
            }
        }
        1
    }
    let mut find = Find { pid, title: String::new() };
    // SAFETY: the callback only reads windows and writes `find`.
    unsafe { EnumWindows(Some(each), &mut find as *mut Find as LPARAM) };
    let fps = find
        .title
        .split_whitespace()
        .zip(find.title.split_whitespace().skip(1))
        .find(|(_, unit)| unit.starts_with("fps"))
        .and_then(|(n, _)| n.parse::<f32>().ok());
    json!({ "running": true, "pid": pid, "title": find.title, "fps": fps })
}

fn stop() {
    let _ = Command::new("taskkill").args(["/IM", "victory.exe", "/F"]).creation_flags(CREATE_NO_WINDOW).status();
}

/// The newest run log's last lines (`start-amd.ps1` writes them, UTF-16 from PowerShell).
fn last_log() -> Value {
    let logs = data_dir().join("logs");
    let newest = std::fs::read_dir(&logs).ok().and_then(|entries| {
        entries
            .filter_map(Result::ok)
            .filter(|e| e.file_name().to_string_lossy().starts_with("run-"))
            .max_by_key(|e| e.metadata().and_then(|m| m.modified()).ok())
    });
    let Some(entry) = newest else { return json!({ "file": null, "lines": [] }) };
    let bytes = std::fs::read(entry.path()).unwrap_or_default();
    let text = if bytes.len() > 1 && (bytes[..2] == [0xff, 0xfe] || bytes[1] == 0) {
        let words: Vec<u16> = bytes.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        String::from_utf16_lossy(&words)
    } else {
        String::from_utf8_lossy(&bytes).to_string()
    };
    let clean: String = text.replace('\r', "").replace('\u{feff}', "");
    let mut lines: Vec<String> = clean.lines().filter(|l| !l.trim().is_empty()).map(strip_ansi).collect();
    let keep = lines.len().saturating_sub(40);
    lines.drain(..keep);
    json!({ "file": entry.path().display().to_string(), "lines": lines })
}

fn strip_ansi(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            for d in chars.by_ref() {
                if d.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn open(path: &Path) {
    let _ = Command::new("explorer.exe").arg(path).spawn();
}

/// One message from the page: `{ id, cmd, args }`; the answer goes back to `window.__reply`.
fn handle(root: &Path, message: &str) -> (u64, Value) {
    let request: Value = serde_json::from_str(message).unwrap_or(Value::Null);
    let id = request["id"].as_u64().unwrap_or(0);
    let args = &request["args"];
    let answer = match request["cmd"].as_str().unwrap_or("") {
        "state" => {
            let played = recent();
            let games: Vec<Value> = game_entries(root)
                .iter()
                .enumerate()
                .map(|(i, (d, from))| {
                    let mut g = game_info(i, d);
                    g["from"] = json!(from);
                    g["played"] = json!(played.get(&d.to_ascii_lowercase()).copied().unwrap_or(0));
                    g
                })
                .collect();
            json!({
            "games": games,
            "libraries": read_list(&libraries_file()),
            "options": options(),
            "root": root.display().to_string(),
            "built": root.join("target").join("diag").join("victory.exe").is_file(),
            "view": std::env::var("VICTORY_LAUNCHER_VIEW").unwrap_or_default(),
            })
        }
        "status" => json!({ "game": running(), "log": last_log() }),
        "save" => json!({ "ok": save_options(args).is_ok() }),
        "launch" | "prepare" => {
            let dir = args["dir"].as_str().unwrap_or_default();
            if request["cmd"] == "launch" {
                note_played(dir);
            }
            match start(root, dir, &args["options"], request["cmd"] == "prepare") {
                Ok(()) => json!({ "ok": true }),
                Err(e) => json!({ "ok": false, "error": e }),
            }
        }
        "stop" => {
            stop();
            json!({ "ok": true })
        }
        "add-game" => {
            let dir = args["dir"].as_str().unwrap_or_default().trim().trim_matches('"').to_string();
            if !holds_game(Path::new(&dir)) {
                json!({ "ok": false, "error": "No game_*.exe in that folder. For a folder full of games, add it as a library folder." })
            } else {
                let mut list: Vec<String> = std::fs::read_to_string(games_file())
                    .ok()
                    .and_then(|t| serde_json::from_str(&t).ok())
                    .unwrap_or_default();
                if !list.iter().any(|x| x.eq_ignore_ascii_case(&dir)) {
                    list.push(dir);
                }
                let _ = std::fs::create_dir_all(data_dir());
                let ok = std::fs::write(games_file(), serde_json::to_string_pretty(&list).unwrap_or_default()).is_ok();
                json!({ "ok": ok })
            }
        }
        "remove-game" => {
            let dir = args["dir"].as_str().unwrap_or_default();
            let list: Vec<String> = std::fs::read_to_string(games_file())
                .ok()
                .and_then(|t| serde_json::from_str::<Vec<String>>(&t).ok())
                .unwrap_or_default()
                .into_iter()
                .filter(|x| !x.eq_ignore_ascii_case(dir))
                .collect();
            let ok = std::fs::write(games_file(), serde_json::to_string_pretty(&list).unwrap_or_default()).is_ok();
            json!({ "ok": ok })
        }
        "add-library" => {
            let dir = args["dir"].as_str().unwrap_or_default().trim().trim_matches('"').trim_end_matches('\\').to_string();
            if !Path::new(&dir).is_dir() {
                json!({ "ok": false, "error": "That folder does not exist." })
            } else {
                let games = scan_library(&dir).len();
                let mut list = read_list(&libraries_file());
                if !list.iter().any(|x| x.eq_ignore_ascii_case(&dir)) {
                    list.push(dir);
                }
                json!({ "ok": write_list(&libraries_file(), &list), "games": games })
            }
        }
        "remove-library" => {
            let dir = args["dir"].as_str().unwrap_or_default();
            let list: Vec<String> = read_list(&libraries_file()).into_iter().filter(|x| !x.eq_ignore_ascii_case(dir)).collect();
            json!({ "ok": write_list(&libraries_file(), &list) })
        }
        "open-logs" => {
            open(&data_dir().join("logs"));
            json!({ "ok": true })
        }
        "open-game" => {
            open(Path::new(args["dir"].as_str().unwrap_or_default()));
            json!({ "ok": true })
        }
        "open-victory" => {
            open(root);
            json!({ "ok": true })
        }
        other => json!({ "ok": false, "error": format!("unknown command {other}") }),
    };
    (id, answer)
}

/// `http://app.localhost/art/<game>/<file>`: a picture from that game's folder.
fn art(root: &Path, request: &Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
    let path = request.uri().path().trim_start_matches('/');
    let mut parts = path.splitn(3, '/');
    let found = (|| {
        if parts.next()? != "art" {
            return None;
        }
        let index: usize = parts.next()?.parse().ok()?;
        let file = parts.next()?;
        if file.contains("..") || file.contains(':') {
            return None;
        }
        let dir = game_dirs(root).get(index)?.clone();
        std::fs::read(Path::new(&dir).join(file)).ok()
    })();
    match found {
        Some(bytes) => {
            let kind = if path.ends_with(".png") { "image/png" } else if path.ends_with(".jpg") { "image/jpeg" } else { "application/octet-stream" };
            Response::builder().header(header::CONTENT_TYPE, kind).body(Cow::Owned(bytes)).unwrap()
        }
        None => Response::builder().status(404).body(Cow::Borrowed(&[][..])).unwrap(),
    }
}

enum UserEvent {
    Message(String),
}

fn main() -> wry::Result<()> {
    let root = root();
    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let window = WindowBuilder::new()
        .with_title("VIctory Launcher")
        .with_inner_size(tao::dpi::LogicalSize::new(1440.0, 860.0))
        .with_min_inner_size(tao::dpi::LogicalSize::new(1000.0, 640.0))
        .build(&event_loop)
        .expect("a window");
    let art_root = root.clone();
    let webview = WebViewBuilder::new()
        .with_html(PAGE)
        .with_custom_protocol("app".into(), move |_id, request| art(&art_root, &request))
        .with_ipc_handler(move |request: Request<String>| {
            let _ = proxy.send_event(UserEvent::Message(request.body().clone()));
        })
        .with_background_color((10, 12, 14, 255))
        .build(&window)?;

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::UserEvent(UserEvent::Message(message)) => {
                let (id, answer) = handle(&root, &message);
                let _ = webview.evaluate_script(&format!("window.__reply({id}, {answer})"));
            }
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => *control_flow = ControlFlow::Exit,
            _ => {}
        }
    });
}
