//! The F1 settings menu (after arnoudstorm/VIctory-cycle-vi's, made for this tree's AMD launcher). F1
//! shows and hides it while our window has the focus; Up/Down pick a line, Left/Right (or Enter) change a
//! setting, Enter runs an action (save and restart, prepare shaders and pipelines, reset, close), Esc
//! closes. While it is shown the title sees no keyboard (`crate::SETTINGS_MENU_OPEN`, read by the input
//! module); a pad still works.
//!
//! The settings are read once at start, so a change is saved at once to the file `VICTORY_MENU_FILE`
//! names (`scripts\start-amd.ps1` sets it to `%LOCALAPPDATA%\victory-belobug\victory-settings.txt` and
//! applies it at every start; `Launcher.cmd`'s menu shows and keeps the same choices) and takes effect at
//! the next start, unless it is marked NOW. "SAVE AND RESTART NOW" starts the launcher again
//! (`VICTORY_MENU_PLAY`) and ends this run. The `VICTORY_MENU_...` settings are the launcher's own choices
//! (console, ray tracing, output, render scale, relay), which it turns into the layer's switches; the
//! others are the switches themselves.
//!
//! The lines come from `scripts\graphics-settings.txt`, compiled in, which Launcher.cmd's Graphics screen
//! reads too. F1 opens on the game's own graphics, as a PC game's settings screen has them (textures,
//! shadows, world detail, lighting and ray tracing), with a Low / Medium / High / Ultra preset that sets them
//! at once; a second page holds the layer's display, FSR and speed settings.
//! High is the console's own settings; the title's own quality settings are changed by byte-checked
//! patches at start (`victory_loader::engine`), whose outcome the line picked shows.
//!
//! Drawn as the stats panel is: white text on a black box, copied onto the swap chain's buffer, in the
//! middle of the picture.

use std::sync::atomic::Ordering;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_DOWN, VK_ESCAPE, VK_F1, VK_LEFT, VK_RETURN, VK_RIGHT, VK_UP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

use super::font::{colours, glyph};
use super::{Host, HostList, transition};

const GLYPH: (u32, u32) = (5, 7);
const CELL: (u32, u32) = (6, 9);
const COLUMNS: u32 = 60;
/// Lines of the box: a title, a help line, a blank, the settings shown (with their group headings), a
/// blank, what the line picked does (`about`, else blank), when it applies, a note.
const ROWS: usize = 20;
const LINES: u32 = ROWS as u32 + 9;
const RIM: u32 = 4;
const UPLOADS: usize = 4;

/// The settings, in one table with Launcher.cmd's Graphics screen (`scripts\menu-amd.ps1` reads it too).
const TABLE: &str = include_str!("../../../../scripts/graphics-settings.txt");

/// A setting: its group, the variable, its name in the menu, the values it takes (`""`: not set, the
/// build's own default), whether a change applies at once, what the Low, Medium, High and Ultra presets
/// set it to, and what is said of it while it is picked.
struct Item {
    /// The page it is on: the game's own graphics ([`PAGES`]`[0]`, where the menu opens) or the layer's.
    page: usize,
    group: &'static str,
    var: &'static str,
    label: &'static str,
    values: Vec<(&'static str, &'static str)>,
    live: bool,
    presets: Option<[&'static str; 4]>,
    about: [&'static str; 3],
}

/// The menu's pages, in the table's `page/group` field: the game's own graphics first (where F1 opens), then
/// the layer's display, FSR and speed settings.
const PAGES: [&str; 2] = ["GAME GRAPHICS", "DISPLAY, FSR + PERFORMANCE"];
const QUALITY: &str = "VICTORY_MENU_QUALITY";
/// The presets' values of [`QUALITY`], in the order of [`Item::presets`].
const LEVELS: [&str; 4] = ["low", "medium", "high", "ultra"];
const CUSTOM: &str = "custom";
const CONSOLE: &str = "VICTORY_MENU_CONSOLE";
const RT: &str = "VICTORY_MENU_RT";
const SCALE: &str = "VICTORY_MENU_SCALE";
const FSR: &str = "VICTORY_FSR_4K";
const FRAMEGEN: &str = "VICTORY_FSR_FRAMEGEN";
const FSR_VERSION: &str = "VICTORY_FSR_PROVIDER";
const NONE: [&str; 3] = ["", "", ""];

/// `text` in capitals, without the characters the font has no picture for, in lines of at most `width`.
fn wrapped(text: &str, width: usize) -> Vec<String> {
    let text: String = text.to_ascii_uppercase().chars().filter(|c| *c != '\'' && *c != '"').collect();
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match lines.last_mut() {
            Some(line) if line.len() + 1 + word.len() <= width => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_owned()),
        }
    }
    lines
}

/// The table's lines: `page/group | switch | name | when | values | presets | about` (the file says more).
fn parse(table: &'static str) -> Vec<Item> {
    let leak = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
    let mut items = Vec::new();
    for line in table.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let f: Vec<&'static str> = line.splitn(7, '|').map(str::trim).collect();
        let [place, var, label, when, values, presets, about] = f[..] else {
            tracing::warn!(line, "settings menu: a line of the table without its 7 fields");
            continue;
        };
        let (page, group) = place.split_once('/').map_or((PAGES[0], place), |(p, g)| (p.trim(), g.trim()));
        let page = PAGES.iter().position(|p| p.eq_ignore_ascii_case(page)).unwrap_or(0);
        let values = values.split(';').map(|v| v.split_once('=').map_or((v.trim(), v.trim()), |(v, n)| (v.trim(), n.trim()))).collect();
        let presets = <[&str; 4]>::try_from(presets.split(';').map(str::trim).collect::<Vec<_>>()).ok();
        let mut lines = wrapped(about, COLUMNS as usize - 2).into_iter().map(leak);
        let about = [lines.next().unwrap_or(""), lines.next().unwrap_or(""), lines.next().unwrap_or("")];
        items.push(Item { page, group, var, label, values, live: when.eq_ignore_ascii_case("now"), presets, about });
    }
    items
}

fn items() -> &'static [Item] {
    static ITEMS: OnceLock<Vec<Item>> = OnceLock::new();
    ITEMS.get_or_init(|| parse(TABLE))
}

fn item_at(var: &str) -> Option<usize> {
    items().iter().position(|i| i.var == var)
}

/// The lines after the settings (the first, the other page's, is named by [`Menu::page_line`]).
const ACTIONS: [&str; 5] = ["", "SAVE AND RESTART NOW", "PREPARE SHADERS + PIPELINES (RESTARTS)", "RESET ALL TO LAUNCHER DEFAULTS", "CLOSE"];
const OTHER_PAGE: usize = 0;
const PREPARE: usize = 2;
const ABOUT_PREPARE: [&str; 3] = [
    "MAKES EVERY SHADER AND PIPELINE AHEAD (A FEW MINUTES),",
    "THEN STARTS THE GAME AGAIN: NO LOAD-IN FREEZES. ONCE",
    "AFTER EACH NEW BUILD OR DRIVER, AND FOR EACH SETTING SET.",
];
const CONFIRM_PREPARE: &str = "ENTER AGAIN: SAVE, CLOSE THE GAME AND PREPARE";

fn get(var: &str) -> String {
    std::env::var(var).unwrap_or_default()
}

/// Whether the F1 menu is there at all (`VICTORY_MENU=0`: not; on by default).
pub(super) fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_MENU").is_none_or(|v| v != "0"))
}

/// Where the menu saves: the file `VICTORY_MENU_FILE` names; else the one the launcher reads,
/// `%LOCALAPPDATA%\victory-belobug\victory-settings.txt`.
fn settings_file() -> Option<std::path::PathBuf> {
    let set = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(std::path::PathBuf::from);
    set("VICTORY_MENU_FILE").or_else(|| set("LOCALAPPDATA").map(|base| base.join("victory-belobug").join("victory-settings.txt")))
}

/// Starts `command_line` in a console window of its own (`std::process::Command` hands its child this
/// process's standard handles: the restarted launcher would write into this run's pipe and log).
fn new_console(command_line: &str) -> std::io::Result<()> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{CREATE_NEW_CONSOLE, CreateProcessW, PROCESS_INFORMATION, STARTUPINFOW};
    let mut line: Vec<u16> = command_line.encode_utf16().chain(Some(0)).collect();
    // SAFETY: plain structs, zero is their empty value.
    let mut startup: STARTUPINFOW = unsafe { std::mem::zeroed() };
    startup.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
    // SAFETY: as above.
    let mut process: PROCESS_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: `line` is a writable, terminated UTF-16 string; no handles inherited.
    let made = unsafe {
        CreateProcessW(
            std::ptr::null(),
            line.as_mut_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            0,
            CREATE_NEW_CONSOLE,
            std::ptr::null(),
            std::ptr::null(),
            &startup,
            &mut process,
        )
    };
    if made == 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: the two handles CreateProcessW gave, closed once.
    unsafe {
        CloseHandle(process.hThread);
        CloseHandle(process.hProcess);
    }
    Ok(())
}

fn index_of(item: &Item, value: &str) -> Option<usize> {
    item.values.iter().position(|(v, _)| *v == value)
}

/// What the menu shows for `value`: its label, an unknown value as itself, an unset one as "NOT SET".
fn shown_value(item: &Item, value: &str) -> String {
    match index_of(item, value) {
        Some(i) => item.values[i].1.to_owned(),
        None if value.is_empty() => "NOT SET".to_owned(),
        None => value.to_ascii_uppercase(),
    }
}

/// The preset every line with presets matches (`custom` if none).
fn preset_of(values: &[String]) -> &'static str {
    let with: Vec<(usize, [&str; 4])> = items().iter().enumerate().filter_map(|(i, item)| item.presets.map(|p| (i, p))).collect();
    LEVELS.iter().enumerate().find(|(l, _)| with.iter().all(|(i, p)| values[*i] == p[*l])).map_or(CUSTOM, |(_, name)| *name)
}

/// Keys pressed, gathered on a thread of their own every 10 ms: a frame lasts 50 ms and more, and a
/// short press would fall between two frames.
fn keys() -> &'static Mutex<Vec<u16>> {
    static KEYS: OnceLock<Mutex<Vec<u16>>> = OnceLock::new();
    KEYS.get_or_init(|| {
        let _ = std::thread::Builder::new().name("settings menu keys".into()).spawn(|| {
            const WATCHED: [u16; 7] = [VK_F1, VK_UP, VK_DOWN, VK_LEFT, VK_RIGHT, VK_RETURN, VK_ESCAPE];
            let mut was = [false; WATCHED.len()];
            loop {
                std::thread::sleep(Duration::from_millis(10));
                let mut process = 0;
                // SAFETY: plain queries; room for the answer.
                unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut process) };
                let ours = process == std::process::id();
                for (i, &vk) in WATCHED.iter().enumerate() {
                    // SAFETY: a plain query.
                    let down = ours && unsafe { GetAsyncKeyState(i32::from(vk)) } < 0;
                    if down && !was[i] {
                        keys().lock().unwrap_or_else(|e| e.into_inner()).push(vk);
                    }
                    was[i] = down;
                }
            }
        });
        Mutex::new(Vec::new())
    })
}

/// The box's size in pixels.
const fn size(scale: u32) -> (u32, u32) {
    ((COLUMNS * CELL.0 + 2 * RIM) * scale, (LINES * CELL.1 + 2 * RIM) * scale)
}

fn lit(lines: &[String], x: u32, y: u32) -> bool {
    let (Some(x), Some(y)) = (x.checked_sub(RIM), y.checked_sub(RIM)) else {
        return false;
    };
    if x % CELL.0 >= GLYPH.0 || y % CELL.1 >= GLYPH.1 || x / CELL.0 >= COLUMNS {
        return false;
    }
    let Some(&c) = lines.get((y / CELL.1) as usize).and_then(|l| l.as_bytes().get((x / CELL.0) as usize)) else {
        return false;
    };
    (glyph(c.to_ascii_uppercase())[(y % CELL.1) as usize] >> (GLYPH.0 - 1 - x % CELL.0)) & 1 != 0
}

fn painted(lines: &[String], scale: u32, colours: [&[u8]; 2], pitch: usize) -> Vec<u8> {
    let (width, height) = size(scale);
    let bytes = colours[0].len();
    let mut out = vec![0; pitch * height as usize];
    for y in 0..height / scale {
        let top = pitch * (y * scale) as usize;
        for x in 0..width / scale {
            let colour = colours[usize::from(lit(lines, x, y))];
            for i in 0..scale {
                let at = top + (x * scale + i) as usize * bytes;
                out[at..at + bytes].copy_from_slice(colour);
            }
        }
        for i in 1..scale as usize {
            out.copy_within(top..top + pitch, top + i * pitch);
        }
    }
    out
}

struct Buffers {
    format: DXGI_FORMAT,
    scale: u32,
    pitch: u32,
    uploads: Vec<(ID3D12Resource, *mut u8)>,
    card: ID3D12Resource,
    turn: usize,
    fresh: bool,
    /// The card's buffer was copied into before (it is in the copy-source state; at first it is in the
    /// common state, promoted by the first copy).
    used: bool,
}

// SAFETY: free-threaded resources, and memory only written under the presenter's lock.
unsafe impl Send for Buffers {}

impl Buffers {
    fn new(host: &Host, format: DXGI_FORMAT, scale: u32) -> Option<Buffers> {
        let (width, height) = size(scale);
        let pitch = (width * colours(format)?[0].len() as u32).next_multiple_of(256);
        let bytes = u64::from(pitch) * u64::from(height);
        let uploads = (0..UPLOADS).map(|_| host.upload_buffer(bytes)).collect::<Option<Vec<_>>>()?;
        let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            Width: bytes,
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            ..Default::default()
        };
        let mut card: Option<ID3D12Resource> = None;
        // SAFETY: plain creation of a buffer.
        unsafe {
            host.device
                .CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COMMON, None, &mut card)
                .ok()?;
        }
        Some(Buffers { format, scale, pitch, uploads, card: card?, turn: 0, fresh: false, used: false })
    }

    fn write(&mut self, lines: &[String]) {
        let Some(colours) = colours(self.format) else { return };
        let picture = painted(lines, self.scale, colours, self.pitch as usize);
        self.turn = (self.turn + 1) % UPLOADS;
        // SAFETY: a mapped upload buffer of the picture's size, which the card read frames ago.
        unsafe { std::ptr::copy_nonoverlapping(picture.as_ptr(), self.uploads[self.turn].1, picture.len()) };
        self.fresh = true;
    }
}

/// The menu of a presenter.
pub(super) struct Menu {
    /// The values chosen, by item (as at start until changed), and at start.
    values: Vec<String>,
    started: Vec<String>,
    /// The line picked: an item, or an action after them.
    at: usize,
    /// The page shown ([`PAGES`]).
    page: usize,
    note: String,
    changed: bool,
    buffers: Option<Buffers>,
    failed: bool,
}

impl Menu {
    pub(super) fn new() -> Menu {
        // The key thread now: F1 must be seen while the menu is closed.
        let _ = keys();
        // `VICTORY_MENU_OPEN=1`: shown from the start (to look at it in a run nobody presses keys in).
        if enabled() && std::env::var_os("VICTORY_MENU_OPEN").is_some_and(|v| v == "1") {
            crate::SETTINGS_MENU_OPEN.store(true, Ordering::Relaxed);
        }
        let mut menu = Menu::with(items().iter().map(|i| get(i.var)).collect());
        menu.changed = true;
        menu
    }

    /// A menu with these values (the preset's worked out from the rest).
    fn with(mut values: Vec<String>) -> Menu {
        if let Some(q) = item_at(QUALITY) {
            values[q] = preset_of(&values).to_owned();
        }
        Menu { started: values.clone(), values, at: 0, page: 0, note: String::new(), changed: false, buffers: None, failed: false }
    }

    fn open() -> bool {
        crate::SETTINGS_MENU_OPEN.load(Ordering::Relaxed)
    }

    fn value(&self, var: &str) -> &str {
        item_at(var).map_or("", |i| self.values[i].as_str())
    }

    /// Row `row` is left out: the Series X render scale on Series S and while FSR sets the size, frame
    /// generation and the FSR version while FSR is off, and the light estimate's lines with ray tracing on
    /// (they act without it only).
    fn hidden(&self, row: usize) -> bool {
        let series_s = self.value(CONSOLE) == "series-s";
        let fsr = !matches!(self.value(FSR), "" | "0");
        let rt = self.value(RT) != "0";
        items().get(row).is_some_and(|i| i.page != self.page || match i.var {
            SCALE => series_s || fsr,
            FRAMEGEN | FSR_VERSION => !fsr,
            "VICTORY_AMBIENT" | "VICTORY_AMBIENT_REFLECT" => rt,
            _ => false,
        })
    }

    fn rows(&self) -> Vec<usize> {
        (0..items().len() + ACTIONS.len()).filter(|r| !self.hidden(*r)).collect()
    }

    /// The row shown `step` (+1 / -1) from the one picked, round the ends.
    fn step(&self, step: isize) -> usize {
        let rows = self.rows();
        let n = rows.len() as isize;
        match rows.iter().position(|r| *r == self.at) {
            Some(p) => rows[(p as isize + step).rem_euclid(n) as usize],
            None => rows.iter().copied().find(|r| *r > self.at).unwrap_or(rows[0]),
        }
    }

    /// The line that goes to the other page.
    fn page_line(&self) -> String {
        if self.page == 0 { format!("MORE: {} >", PAGES[1]) } else { format!("< BACK TO {}", PAGES[0]) }
    }

    /// Shows the other page, its first line picked.
    fn turn_page(&mut self) {
        self.page = (self.page + 1) % PAGES.len();
        self.at = self.rows()[0];
        self.note.clear();
    }

    /// When the line picked applies: now, or at the next start (and for the title's own settings, whether
    /// this run's patch of them took).
    fn when(&self) -> String {
        let Some(item) = items().get(self.at) else { return String::new() };
        if item.live {
            return "APPLIES NOW".to_owned();
        }
        let status = item.var.strip_prefix("VICTORY_").and_then(|name| std::env::var(format!("VICTORY_ENGINE_STATUS_{name}")).ok());
        match status.as_deref() {
            Some("Done") => "NEEDS A RESTART. THIS RUN: GAME PATCHED".to_owned(),
            Some(other) => format!("NEEDS A RESTART. THIS RUN: NOT PATCHED ({})", other.to_ascii_uppercase()),
            None => "NEEDS A RESTART (SAVE AND RESTART NOW, BELOW)".to_owned(),
        }
    }

    fn lines(&self) -> Vec<String> {
        // The rows shown, a heading over each group's first.
        let mut entries: Vec<(Option<usize>, String)> = Vec::new();
        let mut group = "";
        for row in self.rows() {
            let now = items().get(row).map_or("", |i| i.group);
            if now != group {
                group = now;
                entries.push((None, format!("- {} -", if now.is_empty() { "ACTIONS" } else { now })));
            }
            let cursor = if row == self.at { '>' } else { ' ' };
            let line = if let Some(item) = items().get(row) {
                let value = &self.values[row];
                let mark = if *value != self.started[row] { if item.live { " *NOW" } else { " *" } } else if item.live { " NOW" } else { "" };
                format!("{cursor} {:<29} < {} >{mark}", item.label, shown_value(item, value))
            } else {
                let action = row - items().len();
                format!("{cursor} {}", if action == OTHER_PAGE { self.page_line() } else { ACTIONS[action].to_owned() })
            };
            entries.push((Some(row), line.chars().take(COLUMNS as usize).collect()));
        }
        let total = entries.len();
        let at = entries.iter().position(|(r, _)| *r == Some(self.at)).unwrap_or(0);
        let first = at.saturating_sub(ROWS / 2).min(total.saturating_sub(ROWS));
        let mut out = vec![
            format!("{:<44}F1 OR ESC CLOSES", format!("SETTINGS: {}", PAGES[self.page])),
            "UP/DOWN PICK  LEFT/RIGHT CHANGE  ENTER DOES IT".to_owned(),
            String::new(),
        ];
        out.extend(entries.into_iter().skip(first).take(ROWS).map(|(_, l)| l));
        while out.len() < 3 + ROWS {
            out.push(String::new());
        }
        out.push(String::new());
        let about = if self.at == items().len() + PREPARE { ABOUT_PREPARE } else { items().get(self.at).map_or(NONE, |i| i.about) };
        out.extend(about.iter().map(|l| (*l).to_owned()));
        out.push(self.when());
        out.push(if self.note.is_empty() { "* = CHANGED: APPLIES AT THE NEXT START UNLESS NOW".to_owned() } else { self.note.clone() });
        out
    }

    /// Changes item `i` by `step` (+1 / -1) through its values. The preset sets every line it has a value
    /// for (and never steps onto "custom"); any of those lines changed by hand shows the preset that matches.
    fn change(&mut self, i: usize, step: isize) {
        let item = &items()[i];
        let n = item.values.len() as isize;
        let mut next = index_of(item, &self.values[i]).map_or(if step > 0 { -1 } else { n }, |x| x as isize);
        loop {
            next = (next + step).rem_euclid(n);
            if !(item.var == QUALITY && item.values[next as usize].0 == CUSTOM) {
                break;
            }
        }
        self.values[i] = item.values[next as usize].0.to_owned();
        if item.live {
            self.apply_live(i);
        }
        if item.var == QUALITY
            && let Some(level) = LEVELS.iter().position(|l| *l == self.values[i])
        {
            for (j, other) in items().iter().enumerate() {
                if let Some(presets) = other.presets
                    && self.values[j] != presets[level]
                {
                    presets[level].clone_into(&mut self.values[j]);
                    if other.live {
                        self.apply_live(j);
                    }
                }
            }
        } else if item.presets.is_some()
            && let Some(q) = item_at(QUALITY)
        {
            self.values[q] = preset_of(&self.values).to_owned();
        }
        self.note.clear();
    }

    /// A setting read at each use: changed in this run at once.
    fn apply_live(&self, i: usize) {
        let (var, value) = (items()[i].var, &self.values[i]);
        match var {
            "VICTORY_PANEL" => super::panel::shown().store(value == "1", Ordering::Relaxed),
            "VICTORY_VRS" => crate::vrs::set_live(value),
            "VICTORY_BVH_BUILD_EVERY" => crate::pipeline::set_build_every(value),
            _ => {}
        }
    }

    /// Writes the changed values over those in the settings file.
    fn save(&mut self) -> bool {
        let Some(path) = settings_file() else {
            self.note = "NO FOLDER FOR THE SETTINGS FILE".to_owned();
            return false;
        };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let mut kept: Vec<(String, String)> = std::fs::read_to_string(&path)
            .unwrap_or_default()
            .lines()
            .filter_map(|l| l.split_once('=').map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned())))
            .filter(|(k, _)| k.starts_with("VICTORY_"))
            .collect();
        for (i, item) in items().iter().enumerate() {
            if self.values[i] == self.started[i] {
                continue;
            }
            kept.retain(|(k, _)| k != item.var);
            kept.push((item.var.to_owned(), self.values[i].clone()));
        }
        let mut text = String::from("# Saved by the F1 menu and Launcher.cmd; applied over the presets at every start (an empty value: unset).\r\n");
        for (k, v) in &kept {
            text.push_str(&format!("{k}={v}\r\n"));
        }
        match std::fs::write(&path, text) {
            Ok(()) => {
                tracing::info!(path = %path.display(), "settings menu: saved");
                self.started = self.values.clone();
                self.note = "SAVED. APPLIES AT THE NEXT START".to_owned();
                true
            }
            Err(e) => {
                tracing::warn!(error = %e, "settings menu: not saved");
                self.note = "COULD NOT SAVE THE SETTINGS FILE".to_owned();
                false
            }
        }
    }

    /// Starts the launcher again in a new console, a few seconds on, and ends this run. `prepare`: the
    /// launcher makes every shader and pipeline first (`start-amd.ps1 -Prepare`).
    fn restart(&mut self, prepare: bool) {
        let Some(play) = std::env::var_os("VICTORY_MENU_PLAY") else {
            self.note = "SAVED. START THE LAUNCHER AGAIN YOURSELF".to_owned();
            return;
        };
        let play = play.to_string_lossy().replace('\'', "''");
        let command = format!(
            "Start-Sleep 3; {}& '{play}'; if ($LASTEXITCODE) {{ Read-Host 'The start failed (see above). Press Enter to close this window' }}",
            if prepare { format!("& '{play}' -Prepare; ") } else { String::new() }
        );
        match new_console(&format!("powershell.exe -NoProfile -ExecutionPolicy Bypass -Command \"{}\"", command.replace('"', "\\\""))) {
            Ok(()) => {
                tracing::info!(command, prepare, "settings menu: restarting");
                // SAFETY: this process, with nothing of its own left to save.
                unsafe {
                    use windows_sys::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
                    TerminateProcess(GetCurrentProcess(), 0);
                }
                std::process::exit(0);
            }
            Err(e) => {
                tracing::warn!(error = %e, "settings menu: restart failed");
                self.note = "SAVED, BUT THE RESTART FAILED".to_owned();
            }
        }
    }

    /// Removes the settings file: the launcher's presets at the next start.
    fn reset(&mut self) {
        if let Some(path) = settings_file() {
            let _ = std::fs::remove_file(path);
        }
        self.note = "RESET. LAUNCHER DEFAULTS AT THE NEXT START".to_owned();
    }

    /// Changes a setting and saves it at once (a menu closed without the save line lost them).
    fn change_and_save(&mut self, i: usize, step: isize) {
        self.change(i, step);
        if self.save() && items()[i].live {
            self.note = "SAVED. ON NOW".to_owned();
        }
    }

    /// A frame was presented: the keys pressed since the last one.
    pub(super) fn frame(&mut self) {
        let pressed = std::mem::take(&mut *keys().lock().unwrap_or_else(|e| e.into_inner()));
        // `VICTORY_MENU=0` (the launcher's "In-game F1 menu" off): F1 does nothing, the menu never shows.
        if !enabled() {
            crate::SETTINGS_MENU_OPEN.store(false, Ordering::Relaxed);
            return;
        }
        for vk in pressed {
            let open = Self::open();
            if vk == VK_F1 || (open && vk == VK_ESCAPE) {
                crate::SETTINGS_MENU_OPEN.store(!open && vk == VK_F1, Ordering::Relaxed);
                self.note.clear();
                self.changed = true;
                continue;
            }
            if !open {
                continue;
            }
            // Only an Enter right after the first one starts a prepare.
            let confirmed = self.note == CONFIRM_PREPARE;
            if confirmed {
                self.note.clear();
            }
            match vk {
                VK_UP => self.at = self.step(-1),
                VK_DOWN => self.at = self.step(1),
                VK_LEFT | VK_RIGHT if self.at == items().len() + OTHER_PAGE => self.turn_page(),
                VK_LEFT if self.at < items().len() => self.change_and_save(self.at, -1),
                VK_RIGHT if self.at < items().len() => self.change_and_save(self.at, 1),
                VK_RETURN if self.at < items().len() => self.change_and_save(self.at, 1),
                VK_RETURN => match self.at - items().len() {
                    OTHER_PAGE => self.turn_page(),
                    1 => {
                        if self.save() {
                            self.restart(false);
                        }
                    }
                    PREPARE if !confirmed => self.note = CONFIRM_PREPARE.to_owned(),
                    PREPARE => {
                        if self.save() {
                            self.restart(true);
                        }
                    }
                    3 => self.reset(),
                    _ => crate::SETTINGS_MENU_OPEN.store(false, Ordering::Relaxed),
                },
                _ => {}
            }
            self.changed = true;
        }
    }

    /// Records the copy of the box onto `back` (in the copy-destination state), while it is open.
    pub(super) fn draw(&mut self, host: &Host, list: &HostList, back: &ID3D12Resource, (width, height): (u32, u32), format: DXGI_FORMAT) {
        if self.failed || !Self::open() {
            return;
        }
        // Our own copies are not part of a recorded frame (the recorder is in diagnostics builds).
        #[cfg(feature = "diagnostics")]
        let _ours = crate::replay::record::unrecorded();
        let scale = (height / 540).max(1);
        if self.buffers.as_ref().is_none_or(|b| (b.format, b.scale) != (format, scale)) {
            std::mem::forget(self.buffers.take());
            self.buffers = Buffers::new(host, format, scale);
            self.failed = self.buffers.is_none();
            self.changed = true;
        }
        let lines = if self.changed { Some(self.lines()) } else { None };
        let Some(buffers) = &mut self.buffers else { return };
        if let Some(lines) = lines {
            self.changed = false;
            buffers.write(&lines);
        }
        let (w, h) = size(scale);
        let (w, h) = (w.min(width), h.min(height));
        let (x, y) = ((width - w) / 2, (height - h) / 2);
        let list = &list.list;
        // SAFETY: an open list and live resources; the box lies within both.
        unsafe {
            if std::mem::take(&mut buffers.fresh) {
                if std::mem::replace(&mut buffers.used, true) {
                    list.ResourceBarrier(&[transition(&buffers.card, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_COPY_DEST)]);
                }
                list.CopyResource(&buffers.card, &buffers.uploads[buffers.turn].0);
                list.ResourceBarrier(&[transition(&buffers.card, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
            }
            let from = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(&buffers.card),
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                    PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                        Offset: 0,
                        Footprint: D3D12_SUBRESOURCE_FOOTPRINT { Format: format, Width: size(scale).0, Height: size(scale).1, Depth: 1, RowPitch: buffers.pitch },
                    },
                },
            };
            let to = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(back),
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
            };
            let part = D3D12_BOX { left: 0, top: 0, front: 0, right: w, bottom: h, back: 1 };
            list.CopyTextureRegion(&to, x, y, 0, &from, Some(&part));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn menu() -> Menu {
        Menu::with(items().iter().map(|i| i.values[0].0.to_owned()).collect())
    }

    fn at(var: &str) -> usize {
        item_at(var).expect("in the menu")
    }

    #[test]
    fn the_table_is_whole() {
        let items = items();
        assert!(items.len() > 30, "{} lines", items.len());
        for item in items {
            assert!(!item.values.is_empty() && !item.group.is_empty(), "{}", item.var);
            assert!(item.var.starts_with("VICTORY_"), "{}", item.var);
            if let Some(presets) = item.presets {
                for p in presets {
                    assert!(index_of(item, p).is_some(), "{}: preset value {p:?} is not one of its values", item.var);
                }
                // High is the console's own: every engine switch unset.
                assert_eq!(presets[2], "", "{}", item.var);
            }
        }
        // Every line of the about text was kept (3 lines at most).
        for line in TABLE.lines().filter(|l| !l.trim_start().starts_with('#') && !l.trim().is_empty()) {
            let about = line.rsplit('|').next().unwrap_or("");
            assert!(wrapped(about, COLUMNS as usize - 2).len() <= 3, "{about}");
        }
    }

    #[test]
    fn every_line_fits_and_every_character_has_a_picture() {
        let mut menu = menu();
        "ultra".clone_into(&mut menu.values[at(FSR)]);
        "0".clone_into(&mut menu.values[at(RT)]);
        for (page, note) in [0, 1].into_iter().flat_map(|p| ["", CONFIRM_PREPARE, "SAVED. APPLIES AT THE NEXT START", "RESET. LAUNCHER DEFAULTS AT THE NEXT START", "SAVED. START THE LAUNCHER AGAIN YOURSELF"].map(move |n| (p, n))) {
            menu.page = page;
            menu.note = note.to_owned();
            for row in 0..items().len() + ACTIONS.len() {
                menu.at = row;
                let lines = menu.lines();
                assert_eq!(lines.len(), LINES as usize);
                for line in &lines {
                    assert!(line.len() <= COLUMNS as usize, "{line}");
                    for c in line.bytes() {
                        assert_ne!(glyph(c.to_ascii_uppercase()), glyph(b'#'), "{line}: {}", c as char);
                    }
                }
                if !menu.hidden(row) {
                    assert!(lines.iter().any(|l| l.starts_with('>')), "row {row} picked but not shown");
                }
            }
        }
        // Every value's name too, whole (a line is cut at the box's edge).
        for item in items() {
            for (_, name) in &item.values {
                assert!(2 + 29 + 3 + name.len() + 2 <= COLUMNS as usize, "{}: {name}", item.var);
                for c in name.bytes() {
                    assert_ne!(glyph(c.to_ascii_uppercase()), glyph(b'#'), "{}: {name}", item.var);
                }
            }
        }
    }

    #[test]
    fn presets_set_their_lines_and_follow_them() {
        let mut menu = Menu::with(items().iter().map(|i| if i.presets.is_some() { String::new() } else { i.values[0].0.to_owned() }).collect());
        let (q, shadows, aniso) = (at(QUALITY), at("VICTORY_LOW_SHADOWS"), at("VICTORY_ANISO"));
        // Nothing set: the console's own, High.
        assert_eq!(menu.values[q], "high");
        menu.change(q, 1);
        assert_eq!(menu.values[q], "ultra");
        assert_eq!(menu.values[aniso], "16");
        // Round the end, never onto "custom".
        menu.change(q, 1);
        assert_eq!(menu.values[q], "low");
        assert_eq!(menu.values[shadows], "1024");
        menu.change(q, -1);
        assert_eq!(menu.values[q], "ultra");
        // A line changed by hand: custom; back: the preset again.
        menu.change(aniso, 1);
        assert_eq!(menu.values[q], CUSTOM);
        menu.change(aniso, -1);
        assert_eq!(menu.values[q], "ultra");
        assert!(menu.lines().iter().any(|l| l.contains("- SHADOWS -")));
    }

    #[test]
    fn the_game_graphics_come_first_and_fsr_is_on_the_other_page() {
        let mut menu = menu();
        let rows = menu.rows();
        assert_eq!(rows[0], at(QUALITY));
        assert!(rows.contains(&at("VICTORY_LOW_SHADOWS")) && rows.contains(&at(RT)));
        assert!(!rows.contains(&at(FSR)) && !rows.contains(&at(CONSOLE)));
        menu.at = items().len() + OTHER_PAGE;
        assert!(menu.lines().iter().any(|l| l.contains("MORE: DISPLAY, FSR")));
        menu.turn_page();
        let rows = menu.rows();
        assert!(rows.contains(&at(FSR)) && !rows.contains(&at("VICTORY_LOW_SHADOWS")));
        assert_eq!(menu.at, at(CONSOLE));
        menu.turn_page();
        assert_eq!(menu.at, at(QUALITY));
    }

    #[test]
    fn the_render_scale_is_for_series_x_only() {
        let mut menu = menu();
        menu.page = 1;
        let (console, scale) = (at(CONSOLE), at(SCALE));
        assert!(menu.rows().contains(&scale));
        "series-s".clone_into(&mut menu.values[console]);
        assert!(!menu.rows().contains(&scale));
        menu.at = scale - 1;
        assert_eq!(menu.step(1), scale + 1);
    }

    #[test]
    fn fsr_lines_show_where_they_apply() {
        let mut menu = menu();
        menu.page = 1;
        let (console, scale, fsr, framegen, version) = (at(CONSOLE), at(SCALE), at(FSR), at(FRAMEGEN), at(FSR_VERSION));
        // FSR off (the first value): its mode shows, the render scale too, the rest not.
        let rows = menu.rows();
        assert!(rows.contains(&fsr) && rows.contains(&scale));
        assert!(!rows.contains(&framegen) && !rows.contains(&version));
        // FSR on: frame generation and the version show, the render scale is FSR's.
        "performance".clone_into(&mut menu.values[fsr]);
        let rows = menu.rows();
        assert!(rows.contains(&framegen) && rows.contains(&version));
        assert!(!rows.contains(&scale));
        // Series S: FSR and its lines too (to 1080p), never the Series X render scale.
        "series-s".clone_into(&mut menu.values[console]);
        let rows = menu.rows();
        assert!(rows.contains(&fsr) && rows.contains(&framegen) && rows.contains(&version) && !rows.contains(&scale));
        "".clone_into(&mut menu.values[fsr]);
        let rows = menu.rows();
        assert!(rows.contains(&fsr) && !rows.contains(&framegen) && !rows.contains(&scale));
    }

    #[test]
    fn values_cycle_both_ways() {
        let mut menu = menu();
        let i = at(CONSOLE);
        let n = items()[i].values.len();
        for _ in 0..n {
            menu.change(i, 1);
        }
        assert_eq!(menu.values[i], items()[i].values[0].0);
        menu.change(i, -1);
        assert_eq!(menu.values[i], items()[i].values[n - 1].0);
    }
}
