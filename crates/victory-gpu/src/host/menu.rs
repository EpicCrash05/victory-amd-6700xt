//! The F1 settings menu (after arnoudstorm/VIctory-cycle-vi's, made for this tree's AMD launcher). F1
//! shows and hides it while our window has the focus; Up/Down pick a line, Left/Right (or Enter) change a
//! setting, Enter runs an action (save and restart, prepare shaders and pipelines, reset, close), Esc
//! closes. While it is shown the title sees no keyboard (`crate::SETTINGS_MENU_OPEN`, read by the input
//! module); a pad still works.
//!
//! The settings are read once at start, so a change is saved at once to the file `VICTORY_MENU_FILE`
//! names (`scripts\start-amd.ps1` sets it to `%LOCALAPPDATA%\victory-belobug\victory-settings.txt` and
//! applies it at every start; `Launcher.cmd`'s menu shows and keeps the same choices) and takes effect at
//! the next start, unless it is marked LIVE. "SAVE AND RESTART NOW" starts the launcher again
//! (`VICTORY_MENU_PLAY`) and ends this run. The `VICTORY_MENU_...` settings are the launcher's own choices
//! (console, ray tracing, output, render scale, relay), which it turns into the layer's switches; the
//! others are the switches themselves.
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
/// Lines of the box: a title, a help line, a blank, the settings shown, a blank, what the line picked
/// does (`about`, else blank), a note.
const ROWS: usize = 18;
const LINES: u32 = ROWS as u32 + 8;
const RIM: u32 = 4;
const UPLOADS: usize = 4;

/// A setting: the variable, its name in the menu, the values it takes (`""`: not set, the build's own
/// default), whether a change applies at once, and what is said of it while it is picked.
struct Item {
    var: &'static str,
    label: &'static str,
    values: &'static [(&'static str, &'static str)],
    live: bool,
    about: [&'static str; 3],
}

const CONSOLE: &str = "VICTORY_MENU_CONSOLE";
const SCALE: &str = "VICTORY_MENU_SCALE";
const FSR: &str = "VICTORY_FSR_4K";
const FRAMEGEN: &str = "VICTORY_FSR_FRAMEGEN";
const FSR_VERSION: &str = "VICTORY_FSR_PROVIDER";
const NONE: [&str; 3] = ["", "", ""];

/// The first value of each is what the launcher's presets start with.
#[rustfmt::skip]
const ITEMS: &[Item] = &[
    // The launcher's own choices (scripts\start-amd.ps1 turns them into switches).
    Item { var: CONSOLE, label: "CONSOLE", values: &[("series-x", "SERIES X"), ("series-s", "SERIES S (FASTER)")], live: false,
        about: ["SERIES X: THE GAMES OWN UPSCALER FROM 2/3 OF THE SIZE.", "SERIES S: 1280X720 INSIDE, FIDELITYFX TO 1080P.", "SERIES S IS ABOUT TWICE AS FAST ON THE 6700 XT."] },
    Item { var: "VICTORY_MENU_RT", label: "RAY TRACING", values: &[("1", "ON"), ("0", "OFF (FASTER)")], live: false,
        about: ["THE GAMES RAY-TRACED LIGHT AND REFLECTIONS.", "OFF: ABOUT TWICE THE FRAME RATE, REFLECTIONS WRONG,", "INDIRECT LIGHT FROM AN ESTIMATE (LIGHT ESTIMATE)."] },
    Item { var: "VICTORY_MENU_OUTPUT", label: "OUTPUT", values: &[("1440p", "2560X1440"), ("1080p", "1920X1080")], live: false, about: NONE },
    // Series X only (hidden on Series S, which keeps its own size).
    Item { var: SCALE, label: "SERIES X RENDER SCALE", values: &[("default", "2/3 (DEFAULT)"), ("0.58", "0.58 (FASTEST)"), ("0.75", "0.75"), ("0.85", "0.85"), ("1.0", "1.0 (NATIVE)")], live: false,
        about: ["THE SIZE THE GAME DRAWS AT, OF THE OUTPUT.", "SMALLER IS FASTER AND SOFTER.", ""] },
    // AMD's PC FidelityFX in place of the title's upscaler (the DLLs' folder: VICTORY_FIDELITYFX_DIR or
    // victory.toml's fidelityfx_dir, which scripts\start-amd.ps1 checks). The mode sets the size the game draws at:
    // Series X to 4K, Series S to 1080p.
    Item { var: FSR, label: "FSR 4 UPSCALING (AMD PC)", values: &[("", "OFF (GAMES OWN)"), ("quality", "QUALITY"), ("balanced", "BALANCED"), ("performance", "PERFORMANCE"), ("ultra", "ULTRA PERFORMANCE")], live: false,
        about: ["AMD FSR 4 IN PLACE OF THE GAMES OWN UPSCALER. SERIES X", "TO 4K (QUALITY 2560X1440 INSIDE), SERIES S TO 1080P", "(QUALITY 1280X720). PERFORMANCE HALVES EACH SIDE."] },
    // Shown with FSR on only.
    Item { var: FRAMEGEN, label: "FRAME GENERATION (AMD)", values: &[("", "OFF"), ("1", "ON (2X SHOWN)")], live: false,
        about: ["AMD FRAME GENERATION: A MADE FRAME BETWEEN EACH TWO", "THE GAME DRAWS. ABOUT TWICE THE FRAMES SHOWN, THE", "SAME GAME FRAME RATE AND INPUT DELAY."] },
    Item { var: FSR_VERSION, label: "FSR VERSION", values: &[("", "FSR 4 (DEFAULT)"), ("3", "FSR 3.1 (FASTER)")], live: false,
        about: ["FSR 3.1: ABOUT 7 PCT FASTER ON THIS CARD, SOFTER,", "AND MORE ONE-FRAME GLITCHES IN TESTS.", ""] },
    Item { var: "VICTORY_MENU_RELAY", label: "RELAY (SEND WORK AHEAD)", values: &[("1", "ON (FASTER)"), ("0", "OFF")], live: false,
        about: ["SUBMISSIONS SENT AHEAD OF THE CARD: ABOUT 70 PCT MORE", "FRAMES. WITH SERIES X RAY TRACING IT KEEPS 64 LISTS", "IN THE AIR, NOT 160: MORE GAVE ONE-FRAME GLITCHES."] },
    // Shown at once.
    Item { var: "VICTORY_PANEL", label: "STATS PANEL (F3)", values: &[("0", "OFF"), ("1", "ON")], live: true, about: NONE },
    // The layer's switches, at the next start.
    Item { var: "VICTORY_AMBIENT", label: "LIGHT ESTIMATE", values: &[("0.8", "0.8"), ("1", "1"), ("0.5", "0.5"), ("0", "OFF")], live: false,
        about: ["A STAND-IN FOR THE INDIRECT LIGHT. TOO DARK", "INDOORS WITHOUT IT WHEN RAY TRACING IS OFF.", ""] },
    Item { var: "VICTORY_PIPELINE_WAIT_MS", label: "WAIT FOR NEW SHADERS (MS)", values: &[("", "500 (DEFAULT)"), ("100", "100"), ("30", "30"), ("0", "0 (NEVER)")], live: false,
        about: ["A FRAME WAITS THIS LONG FOR A SHADER BEING MADE,", "THEN DRAWS WITHOUT IT: LESS IS SHORTER FREEZES BUT", "MORE POP-IN. PREPARE BELOW MAKES THEM AHEAD."] },
    Item { var: "VICTORY_TEXTURE_LOOK_MS", label: "TEXTURE STREAMING CHECKS (MS)", values: &[("250", "250"), ("100", "100"), ("", "OFF (SLOWER STREAMING)")], live: false,
        about: ["HOW OFTEN TEXTURES WAITING FOR MORE OF THEIR", "MEMORY ARE LOOKED AT: LOWER SHOWS THEM SOONER.", ""] },
    Item { var: "VICTORY_CARD_AWAKE", label: "KEEP CARD CLOCKS UP", values: &[("1", "ON"), ("0", "OFF")], live: false,
        about: ["A SMALL QUEUE KEPT BUSY SO THE DRIVER DOES NOT", "CLOCK THE CARD DOWN BETWEEN SUBMISSIONS.", "OFF SAVES POWER, COSTS FRAME RATE."] },
    Item { var: "VICTORY_PORT_CONSTANTS", label: "CONSTANTS HEAP IN PLACE", values: &[("1", "ON"), ("0", "OFF")], live: false, about: NONE },
    Item { var: "VICTORY_TEXTURE_NO_WAIT", label: "TEXTURE NO WAIT", values: &[("1", "ON"), ("0", "OFF")], live: false, about: NONE },
];

/// The lines after the settings.
const ACTIONS: [&str; 4] = ["SAVE AND RESTART NOW", "PREPARE SHADERS + PIPELINES (RESTARTS)", "RESET ALL TO LAUNCHER DEFAULTS", "CLOSE"];
const PREPARE: usize = 1;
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
        let values: Vec<String> = ITEMS.iter().map(|i| get(i.var)).collect();
        Menu { started: values.clone(), values, at: 0, note: String::new(), changed: true, buffers: None, failed: false }
    }

    fn open() -> bool {
        crate::SETTINGS_MENU_OPEN.load(Ordering::Relaxed)
    }

    fn value(&self, var: &str) -> &str {
        ITEMS.iter().position(|i| i.var == var).map_or("", |i| self.values[i].as_str())
    }

    /// Row `row` is left out: the Series X render scale on Series S and while FSR sets the size, and
    /// frame generation and the FSR version while FSR is off.
    fn hidden(&self, row: usize) -> bool {
        let series_s = self.value(CONSOLE) == "series-s";
        let fsr = !matches!(self.value(FSR), "" | "0");
        ITEMS.get(row).is_some_and(|i| match i.var {
            SCALE => series_s || fsr,
            FRAMEGEN | FSR_VERSION => !fsr,
            _ => false,
        })
    }

    fn rows(&self) -> Vec<usize> {
        (0..ITEMS.len() + ACTIONS.len()).filter(|r| !self.hidden(*r)).collect()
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

    fn lines(&self) -> Vec<String> {
        let rows = self.rows();
        let total = rows.len();
        let at = rows.iter().position(|r| *r == self.at).unwrap_or(0);
        let first = at.saturating_sub(ROWS / 2).min(total.saturating_sub(ROWS));
        let mut out = vec![
            "SETTINGS                       F1 OR ESC CLOSES".to_owned(),
            "UP/DOWN PICK  LEFT/RIGHT CHANGE  ENTER DOES IT".to_owned(),
            String::new(),
        ];
        for &row in &rows[first..(first + ROWS).min(total)] {
            let cursor = if row == self.at { '>' } else { ' ' };
            let line = if let Some(item) = ITEMS.get(row) {
                let value = &self.values[row];
                let mark = if *value != self.started[row] { if item.live { " *LIVE" } else { " *" } } else if item.live { " LIVE" } else { "" };
                format!("{cursor} {:<29} < {} >{mark}", item.label, shown_value(item, value))
            } else {
                format!("{cursor} {}", ACTIONS[row - ITEMS.len()])
            };
            out.push(line.chars().take(COLUMNS as usize).collect());
        }
        while out.len() < 3 + ROWS {
            out.push(String::new());
        }
        out.push(String::new());
        let about = if self.at == ITEMS.len() + PREPARE { ABOUT_PREPARE } else { ITEMS.get(self.at).map_or(NONE, |i| i.about) };
        out.extend(about.iter().map(|l| (*l).to_owned()));
        out.push(if self.note.is_empty() { "* = CHANGED: APPLIES AT THE NEXT START UNLESS LIVE".to_owned() } else { self.note.clone() });
        out
    }

    /// Changes item `i` by `step` (+1 / -1) through its values.
    fn change(&mut self, i: usize, step: isize) {
        let item = &ITEMS[i];
        let n = item.values.len() as isize;
        let now = index_of(item, &self.values[i]).map_or(-1, |x| x as isize);
        let next = if now < 0 { if step > 0 { 0 } else { n - 1 } } else { (now + step).rem_euclid(n) };
        self.values[i] = item.values[next as usize].0.to_owned();
        if item.live {
            self.apply_live(i);
        }
        self.note.clear();
    }

    /// A setting read at each use: changed in this run at once.
    fn apply_live(&self, i: usize) {
        let (var, value) = (ITEMS[i].var, &self.values[i]);
        if var == "VICTORY_PANEL" {
            super::panel::shown().store(value == "1", Ordering::Relaxed);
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
        for (i, item) in ITEMS.iter().enumerate() {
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
        if self.save() && ITEMS[i].live {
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
                VK_LEFT if self.at < ITEMS.len() => self.change_and_save(self.at, -1),
                VK_RIGHT if self.at < ITEMS.len() => self.change_and_save(self.at, 1),
                VK_RETURN if self.at < ITEMS.len() => self.change_and_save(self.at, 1),
                VK_RETURN => match self.at - ITEMS.len() {
                    0 => {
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
                    2 => self.reset(),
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
        let values: Vec<String> = ITEMS.iter().map(|i| i.values[0].0.to_owned()).collect();
        Menu { started: values.clone(), values, at: 0, note: String::new(), changed: false, buffers: None, failed: false }
    }

    #[test]
    fn every_line_fits_and_every_character_has_a_picture() {
        let mut menu = menu();
        let fsr = ITEMS.iter().position(|i| i.var == FSR).expect("in the menu");
        "ultra".clone_into(&mut menu.values[fsr]);
        for note in ["", CONFIRM_PREPARE, "SAVED. APPLIES AT THE NEXT START", "RESET. LAUNCHER DEFAULTS AT THE NEXT START", "SAVED. START THE LAUNCHER AGAIN YOURSELF"] {
            menu.note = note.to_owned();
            for at in 0..ITEMS.len() + ACTIONS.len() {
                menu.at = at;
                let lines = menu.lines();
                assert_eq!(lines.len(), LINES as usize);
                for line in &lines {
                    assert!(line.len() <= COLUMNS as usize, "{line}");
                    for c in line.bytes() {
                        assert_ne!(glyph(c.to_ascii_uppercase()), glyph(b'#'), "{line}: {}", c as char);
                    }
                }
            }
        }
    }

    #[test]
    fn the_render_scale_is_for_series_x_only() {
        let mut menu = menu();
        let at = |var: &str| ITEMS.iter().position(|i| i.var == var).expect("in the menu");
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
        let at = |var: &str| ITEMS.iter().position(|i| i.var == var).expect("in the menu");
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
        let n = ITEMS[0].values.len();
        for _ in 0..n {
            menu.change(0, 1);
        }
        assert_eq!(menu.values[0], ITEMS[0].values[0].0);
        menu.change(0, -1);
        assert_eq!(menu.values[0], ITEMS[0].values[n - 1].0);
    }
}
