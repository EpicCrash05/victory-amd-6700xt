//! `VICTORY_PAD_SCRIPT` (off unless set; from el1xr's fork, GPL-3.0 as this): holds pad
//! inputs for set spans of the run, with or without focus, on the first
//! connected pad or, with none, the keyboard's stand-in pad. Unlike
//! `VICTORY_KEYS` (0.2 s taps of keys, buttons only) it holds a trigger or a
//! stick for as long as asked, so a launch can hold LT at the cell's photo to
//! zoom in. `<input>@<start_s>+<hold_s>[;...]` (`,` separates too), seconds
//! since input started; inputs: `LT`, `RT` (full pull), `A`, `B`, `X`, `Y`,
//! `LB`, `RB`, `LS`, `RS`, `MENU`, `VIEW`, `UP`, `DOWN`, `LEFT`, `RIGHT`, and
//! the sticks pushed full one way: `LX+`, `LX-`, `LY+` (up), `LY-`, `RX+`,
//! `RX-`, `RY+`, `RY-`; or a stick pushed part way, `LX=<v>` .. `RY=<v>` with
//! `v` from -1 to 1 (itspeed #423: `dev.py serve` nudges the camera with
//! `RX=0.35` then `RX=-0.35` so the title's idle camera never starts).
//! Example: `LT@110+6;RT@113+2`. Each span logs `pad script: down` when it
//! starts and `pad script: up` when it ends.

use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use super::PadState;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Input {
    Buttons(u32),
    LeftTrigger,
    RightTrigger,
    LeftX(f32),
    LeftY(f32),
    RightX(f32),
    RightY(f32),
}

#[derive(Clone, Debug, PartialEq)]
struct Span {
    name: String,
    input: Input,
    start: Duration,
    end: Duration,
}

fn input(name: &str) -> Option<Input> {
    use super::*;
    if let Some((stick, v)) = name.split_once('=') {
        let v: f32 = v.trim().parse().ok().filter(|v: &f32| (-1.0..=1.0).contains(v))?;
        return Some(match stick.trim() {
            "LX" => Input::LeftX(v),
            "LY" => Input::LeftY(v),
            "RX" => Input::RightX(v),
            "RY" => Input::RightY(v),
            _ => return None,
        });
    }
    Some(match name {
        "LT" => Input::LeftTrigger,
        "RT" => Input::RightTrigger,
        "A" => Input::Buttons(A),
        "B" => Input::Buttons(B),
        "X" => Input::Buttons(X),
        "Y" => Input::Buttons(Y),
        "LB" => Input::Buttons(LEFT_SHOULDER),
        "RB" => Input::Buttons(RIGHT_SHOULDER),
        "LS" => Input::Buttons(LEFT_STICK),
        "RS" => Input::Buttons(RIGHT_STICK),
        "MENU" => Input::Buttons(MENU),
        "VIEW" => Input::Buttons(VIEW),
        "UP" => Input::Buttons(UP),
        "DOWN" => Input::Buttons(DOWN),
        "LEFT" => Input::Buttons(LEFT),
        "RIGHT" => Input::Buttons(RIGHT),
        "LX+" => Input::LeftX(1.0),
        "LX-" => Input::LeftX(-1.0),
        "LY+" => Input::LeftY(1.0),
        "LY-" => Input::LeftY(-1.0),
        "RX+" => Input::RightX(1.0),
        "RX-" => Input::RightX(-1.0),
        "RY+" => Input::RightY(1.0),
        "RY-" => Input::RightY(-1.0),
        _ => return None,
    })
}

/// The spans of a script; entries that do not parse are left out (logged).
fn parse(script: &str) -> Vec<Span> {
    script
        .split([';', ','])
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
        .filter_map(|entry| {
            let span = (|| {
                let (name, when) = entry.split_once('@')?;
                let (start, hold) = when.split_once('+')?;
                let name = name.trim().to_ascii_uppercase();
                let start = Duration::try_from_secs_f64(start.trim().parse().ok()?).ok()?;
                let hold = Duration::try_from_secs_f64(hold.trim().parse().ok()?).ok()?;
                Some(Span {
                    input: input(&name)?,
                    name,
                    start,
                    // A huge start+hold ("A@1e19+1e19") would overflow and panic on the input path: left out.
                    end: start.checked_add(hold)?,
                })
            })();
            if span.is_none() {
                tracing::warn!(
                    entry,
                    "pad script: an entry that does not parse is left out"
                );
            }
            span
        })
        .collect()
}

/// Puts the inputs of the spans running at `run` onto `pad`.
fn press(spans: &[Span], run: Duration, pad: &mut PadState) {
    for span in spans.iter().filter(|s| (s.start..s.end).contains(&run)) {
        match span.input {
            Input::Buttons(bits) => pad.buttons |= bits,
            Input::LeftTrigger => pad.left_trigger = 1.0,
            Input::RightTrigger => pad.right_trigger = 1.0,
            Input::LeftX(v) => pad.left_x = v,
            Input::LeftY(v) => pad.left_y = v,
            Input::RightX(v) => pad.right_x = v,
            Input::RightY(v) => pad.right_y = v,
        }
    }
}

/// Which spans run at `run`, as a bit per span (the first 64).
fn running(spans: &[Span], run: Duration) -> u64 {
    spans
        .iter()
        .take(64)
        .enumerate()
        .filter(|(_, s)| (s.start..s.end).contains(&run))
        .fold(0, |bits, (i, _)| bits | 1 << i)
}

static SPANS: LazyLock<Vec<Span>> = LazyLock::new(|| {
    // `@<file>`: the script is that file's text (a recording of `VICTORY_PAD_RECORD`).
    let spans = std::env::var("VICTORY_PAD_SCRIPT")
        .map(|s| match s.strip_prefix('@') {
            Some(file) => std::fs::read_to_string(file.trim())
                .map(|text| parse(&text))
                .unwrap_or_else(|e| {
                    tracing::warn!(file, error = %e, "pad script: the file could not be read");
                    Vec::new()
                }),
            None => parse(&s),
        })
        .unwrap_or_default();
    if !spans.is_empty() {
        tracing::info!(
            spans = spans.len(),
            "pad script: VICTORY_PAD_SCRIPT holds pad inputs (diag)"
        );
    }
    spans
});

/// The script's inputs on `pad` at `run` (nothing without the switch), with
/// a line when a span starts or ends.
pub(super) fn apply(run: Duration, pad: &mut PadState) {
    let spans = &*SPANS;
    if spans.is_empty() {
        return;
    }
    static LAST: Mutex<u64> = Mutex::new(0);
    let now = running(spans, run);
    let mut last = LAST
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if now != *last {
        for (i, span) in spans.iter().take(64).enumerate() {
            let (was, is) = (*last >> i & 1 != 0, now >> i & 1 != 0);
            if was != is {
                let state = if is { "down" } else { "up" };
                tracing::info!(
                    input = span.name.as_str(),
                    at_s = run.as_secs_f64(),
                    "pad script: {state}"
                );
            }
        }
        *last = now;
    }
    press(spans, run, pad);
}

/// `VICTORY_PAD_RECORD=<file>` (off unless set): what the pad holds is written to the file as script entries
/// (`<input>@<start_s>+<hold_s>,`) as each one ends, on the same clock `VICTORY_PAD_SCRIPT` plays on, so a drive can
/// be played back (`VICTORY_PAD_SCRIPT=@<file>`). Sticks are rounded to quarter steps with a dead zone of 0.15,
/// triggers count as pulled past 0.3 (the script pulls them full).
struct Recorder {
    file: std::fs::File,
    /// Per channel: the entry held now and since when (seconds).
    held: Vec<Option<(String, f64)>>,
}

const BUTTONS: [(&str, u32); 14] = {
    use super::*;
    [
        ("A", A), ("B", B), ("X", X), ("Y", Y), ("LB", LEFT_SHOULDER), ("RB", RIGHT_SHOULDER), ("LS", LEFT_STICK),
        ("RS", RIGHT_STICK), ("MENU", MENU), ("VIEW", VIEW), ("UP", UP), ("DOWN", DOWN), ("LEFT", LEFT), ("RIGHT", RIGHT),
    ]
};

/// What each channel holds on `pad`: the 14 buttons, LT, RT, then the four stick axes.
fn channels(pad: &PadState) -> Vec<Option<String>> {
    let stick = |name: &str, v: f32| {
        let q = (v * 4.0).round() / 4.0;
        (v.abs() >= 0.15 && q != 0.0).then(|| format!("{name}={q}"))
    };
    let mut out: Vec<Option<String>> = BUTTONS.iter().map(|&(n, bit)| (pad.buttons & bit != 0).then(|| n.to_string())).collect();
    out.push((pad.left_trigger > 0.3).then(|| "LT".to_string()));
    out.push((pad.right_trigger > 0.3).then(|| "RT".to_string()));
    out.push(stick("LX", pad.left_x));
    out.push(stick("LY", pad.left_y));
    out.push(stick("RX", pad.right_x));
    out.push(stick("RY", pad.right_y));
    out
}

static RECORDER: LazyLock<Mutex<Option<Recorder>>> = LazyLock::new(|| {
    let Ok(path) = std::env::var("VICTORY_PAD_RECORD") else {
        return Mutex::new(None);
    };
    match std::fs::File::create(path.trim()) {
        Ok(file) => {
            tracing::info!(file = path.trim(), "pad record: the pad's inputs are written as a script (VICTORY_PAD_RECORD)");
            Mutex::new(Some(Recorder { file, held: vec![None; BUTTONS.len() + 6] }))
        }
        Err(e) => {
            tracing::warn!(file = path.trim(), error = %e, "pad record: the file could not be made");
            Mutex::new(None)
        }
    }
});

/// Notes what `pad` holds at `run` (nothing without the switch).
pub(super) fn record(run: Duration, pad: &PadState) {
    use std::io::Write;
    let mut recorder = RECORDER.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let Some(r) = recorder.as_mut() else { return };
    let now = run.as_secs_f64();
    for (slot, is) in channels(pad).into_iter().enumerate() {
        let same = matches!((&r.held[slot], &is), (Some((was, _)), Some(n)) if was == n) || (r.held[slot].is_none() && is.is_none());
        if same {
            continue;
        }
        if let Some((name, since)) = r.held[slot].take() {
            let _ = write!(r.file, "{name}@{since:.3}+{:.3},
", (now - since).max(0.001));
        }
        r.held[slot] = is.map(|n| (n, now));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channels_round_sticks_and_name_buttons() {
        let pad = PadState { buttons: super::super::A, left_x: 0.62, right_y: -0.1, right_trigger: 0.8, ..Default::default() };
        let c = channels(&pad);
        assert_eq!(c[0].as_deref(), Some("A"));
        assert_eq!(c[15].as_deref(), Some("RT"));
        assert_eq!(c[16].as_deref(), Some("LX=0.5"));
        assert_eq!(c[19], None);
        // What the recorder writes, the player reads back.
        assert_eq!(parse("LX=0.5@1.000+2.500,
RT@0.5+1,").len(), 2);
    }

    fn s(secs: f64) -> Duration {
        Duration::from_secs_f64(secs)
    }

    #[test]
    fn a_start_and_hold_past_the_duration_range_is_left_out_not_a_panic() {
        let spans = parse("A@1e19+1e19;B@1+2");
        assert_eq!(spans.len(), 1);
        assert_eq!(spans[0].name, "B");
        assert!(parse(&format!("A@{}+1", u64::MAX as f64)).is_empty());
    }

    #[test]
    fn a_stick_may_be_pushed_part_way() {
        let spans = parse("RX=0.35@20+0.1;rx=-0.35@20.1+0.1;LY=-1@0+1;RX=1.5@0+1;RT=0.5@0+1");
        assert_eq!(spans.len(), 3);
        let at = |secs| {
            let mut pad = PadState::default();
            press(&spans, s(secs), &mut pad);
            pad
        };
        assert_eq!(at(20.05).right_x, 0.35);
        assert_eq!(at(20.15).right_x, -0.35);
        assert_eq!(at(20.25), PadState::default());
        assert_eq!(at(0.5).left_y, -1.0);
    }

    #[test]
    fn a_held_trigger_is_down_for_its_whole_span_only() {
        let spans = parse("LT@110+5; rt@112.5+1,LY+@1+2");
        assert_eq!(spans.len(), 3);
        let at = |secs| {
            let mut pad = PadState::default();
            press(&spans, s(secs), &mut pad);
            pad
        };
        assert_eq!(at(109.9), PadState::default());
        assert_eq!(at(110.0).left_trigger, 1.0);
        assert_eq!(at(114.9).left_trigger, 1.0);
        assert_eq!(at(115.0), PadState::default());
        let both = at(113.0);
        assert_eq!((both.left_trigger, both.right_trigger), (1.0, 1.0));
        assert_eq!(at(2.0).left_y, 1.0);
        assert_eq!(running(&spans, s(113.0)), 0b011);
    }

    #[test]
    fn buttons_add_to_what_the_pad_holds_and_bad_entries_are_left_out() {
        let spans = parse("A@0+1;ZZ@0+1;B@x+1;LB@0;MENU@0+1");
        assert_eq!(spans.len(), 2);
        let mut pad = PadState {
            buttons: super::super::X,
            ..Default::default()
        };
        press(&spans, s(0.5), &mut pad);
        assert_eq!(
            pad.buttons,
            super::super::X | super::super::A | super::super::MENU
        );
    }

    #[test]
    fn no_script_is_no_spans() {
        assert!(parse("").is_empty());
        assert_eq!(running(&[], s(1.0)), 0);
    }
}
