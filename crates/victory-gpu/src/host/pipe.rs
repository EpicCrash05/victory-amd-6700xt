//! Submissions prepared by one thread and sent by another (`VICTORY_PIPE=1`;
//! `=2`: the same packets, sent at once by the thread that prepared them;
//! off unless set, and then nothing here runs). Needs the relay.
//!
//! The submitting thread prepares a submission sent ahead as far as
//! [`Host::prepare`] goes: the steps done on the card, the asking, the title's
//! bytes under flights' writes, the refreshes, the steps, the preludes; then
//! it seals it: what it declares, the bytes it sends to copies in the card's
//! memory taken out of their CPU sides into memory of its own (noted under a
//! number above every real one, [`crate::shadow::pending_send`]), the
//! references told what its copies put, the heaps' records done. That is a
//! packet ([`Packet`]), which nothing changes from then on. The sending
//! thread takes packets in order and does the rest ([`Host::send_packet`]):
//! the send's number in the queue's order, the lists that bring the copies
//! up to date and compare them, the lists to the queue, the flight into the
//! line, and what follows it there.
//!
//! What the preparing thread must see of a packet in hand is in the line
//! ([`super::Line::packed`]), put there with it under the line's lock: its
//! declared ranges are in `written` (the relay keeps them when it rebuilds
//! that), its steps' copies are among `card_steps::copies`, its
//! bottom-of-pipe writes are looked at by `late_met_known`, and `flying` says
//! yes. A signal of a queue given while packets are in hand goes behind them
//! ([`signal_behind`]).
//!
//! Where the two would not be the same as one thread doing it all, the
//! preparing thread waits until everything sealed is sent ([`drain`]),
//! counted by why: before every wait for flights inside a preparing; before
//! a settle of anyone's ([`super::settle_now`]); before a submission that is
//! not sent ahead, or is our own (a present's copy: [`serial`]); after the
//! line's drain (a read-back); and after a packet that has to be on the card
//! before anything else is prepared (its bytes copied from the CPU sides,
//! memory sizes asked, bottom-of-pipe writes told at once).
//!
//! Locks: the preparing lock ([`PREPARING`]: one preparing or serial
//! submission at a time) → the line → [`PIPE`]. The sending thread takes the
//! submission lock, then the line, the queue's order, the copies' work, and
//! [`PIPE`] alone, never the preparing lock; nobody waits for it while
//! holding the submission lock ([`super::settle_now`] drains first).

use std::cell::Cell;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Condvar, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use super::{Host, Packed, Sealed};

/// Read once: 0 off, 1 a sending thread, 2 sent at once.
fn mode() -> u8 {
    static MODE: OnceLock<u8> = OnceLock::new();
    *MODE.get_or_init(|| {
        let asked = match std::env::var("VICTORY_PIPE").ok().as_deref().map(str::trim) {
            Some("1") => 1,
            Some("2") => 2,
            _ => 0,
        };
        if asked != 0 && !(super::late() && super::relay()) {
            tracing::warn!("VICTORY_PIPE needs submissions sent ahead with the relay (VICTORY_RELAY): off");
            return 0;
        }
        if asked != 0 {
            tracing::info!(
                threaded = asked == 1,
                "submissions sent ahead are prepared and sent as packets (VICTORY_PIPE={asked})"
            );
        }
        asked
    })
}

/// Whether submissions sent ahead go as packets.
pub(crate) fn on() -> bool {
    mode() != 0
}

/// A sealed submission and the title's lists it runs.
pub(crate) struct Packet {
    pub(super) sealed: Sealed,
    pub(super) lists: Vec<crate::list::Detached>,
    pub(super) order: Vec<usize>,
}

// SAFETY: D3D12 objects (free-threaded) and host lists nothing records into
// any more; one owner at a time, handed over under the pipe's lock.
unsafe impl Send for Packet {}

#[allow(clippy::large_enum_variant)]
enum Item {
    Packet(Packet),
    /// A fence signal behind the packets up to this number.
    Signal(usize, u64, u64),
}

struct Pipe {
    items: VecDeque<Item>,
    /// The sending thread holds one: its lists' names.
    sending: Option<Vec<usize>>,
    started: bool,
}

static PIPE: Mutex<Pipe> = Mutex::new(Pipe { items: VecDeque::new(), sending: None, started: false });
static MOVED: Condvar = Condvar::new();
/// One preparing (or submission not sent ahead) at a time.
static PREPARING: Mutex<()> = Mutex::new(());
/// The packets' numbers.
static SEQ: AtomicU64 = AtomicU64::new(0);

/// Packets in the line at most before the preparing thread waits.
const DEPTH: usize = 2;

thread_local! {
    /// This is the sending thread (or does its work, `VICTORY_PIPE=2`).
    static SENDER: Cell<bool> = const { Cell::new(false) };
    /// This thread holds the preparing lock.
    static HOLDS: Cell<bool> = const { Cell::new(false) };
}

fn pipe() -> MutexGuard<'static, Pipe> {
    PIPE.lock().unwrap_or_else(|e| e.into_inner())
}

/// The next packet's number.
pub(super) fn next_seq() -> u64 {
    SEQ.fetch_add(1, Relaxed) + 1
}

/// The preparing lock, held while dropped.
pub(super) struct Held(Option<MutexGuard<'static, ()>>);

impl Drop for Held {
    fn drop(&mut self) {
        if self.0.is_some() {
            HOLDS.with(|h| h.set(false));
        }
    }
}

/// For a preparing ([`Host::prepare`] and [`put`]).
pub(super) fn preparing() -> Held {
    if !on() || HOLDS.with(Cell::get) {
        return Held(None);
    }
    let held = PREPARING.lock().unwrap_or_else(|e| e.into_inner());
    HOLDS.with(|h| h.set(true));
    Held(Some(held))
}

/// For a submission not sent ahead as a packet ([`Host::submit`]): nothing
/// is prepared meanwhile, and everything sealed is sent first.
pub(super) fn serial() -> Held {
    if !on() || SENDER.with(Cell::get) {
        return Held(None);
    }
    let held = preparing();
    drain(DRAIN_SERIAL);
    held
}

/// Why the preparing thread waited for everything sealed to be sent: the
/// `WHY_` places of a wait for flights inside a preparing, and these.
pub(super) const DRAIN_SETTLE: usize = 11;
pub(super) const DRAIN_SERIAL: usize = 12;
pub(crate) const DRAIN_LANE: usize = 13;
pub(super) const DRAIN_ALONE: usize = 14;
const REASONS: usize = 15;

const DRAIN_NAMES: [&str; REASONS] = [
    "",
    "",
    "a synchronous submission or the sweep (inside a preparing)",
    "",
    "a memory value",
    "title memory changed under shader writes",
    "title memory read",
    "a step of ours",
    "lists in the air",
    "bottom-of-pipe writes",
    "a blocking fence wait",
    "a settle (present, fence, value)",
    "a submission not sent ahead, or our own",
    "the line's drain (a read-back)",
    "a packet that goes alone (bytes from the CPU sides, sizes asked, writes told at once)",
];

/// Since the last line: packets sealed, sent; microseconds of preparing (A),
/// of sending (B); microseconds A waited for B (room, drains), B for A
/// (nothing to send); rebuilds of `written`, packets and ranges in hand at
/// them; signals given while a packet before them was in hand; lists taken
/// for reuse while a packet in hand held them; then drains by reason, and
/// their microseconds.
static STATS: [AtomicU64; 11] = [const { AtomicU64::new(0) }; 11];
const SEALED: usize = 0;
const SENT: usize = 1;
const A_US: usize = 2;
const B_US: usize = 3;
const A_WAIT_US: usize = 4;
const B_IDLE_US: usize = 5;
const REBUILDS: usize = 6;
const IN_HAND: usize = 7;
const RANGES: usize = 8;
const EARLY: usize = 9;
const REUSED: usize = 10;
static DRAINS: [[AtomicU64; 2]; REASONS] = [const { [const { AtomicU64::new(0) }; 2] }; REASONS];
/// Waits for room in the line: times, microseconds.
static FULL: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// The relay rebuilt `written` with `packets` in hand holding `ranges`.
pub(super) fn rebuilt(packets: usize, ranges: usize) {
    if !on() {
        return;
    }
    STATS[REBUILDS].fetch_add(1, Relaxed);
    STATS[IN_HAND].fetch_add(packets as u64, Relaxed);
    STATS[RANGES].fetch_add(ranges as u64, Relaxed);
}

/// A list (by [`super::rec::Rec::id`]) is taken for reuse: never one of a
/// packet in hand (counted and said once if it is).
pub(super) fn reused(id: usize) {
    if !on() {
        return;
    }
    let pipe = pipe();
    let held = pipe.sending.as_ref().is_some_and(|ids| ids.contains(&id))
        || pipe.items.iter().any(|item| matches!(item, Item::Packet(p) if p.sealed.ids.contains(&id)));
    drop(pipe);
    if held {
        STATS[REUSED].fetch_add(1, Relaxed);
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| tracing::error!(list = id, "a host list was taken for reuse while a packet in hand holds it (VICTORY_PIPE)"));
    }
}

/// Waits on [`MOVED`] until `done`, saying so every 2 s.
fn wait_until(mut pipe: MutexGuard<'static, Pipe>, what: &str, done: impl Fn(&Pipe) -> bool) -> MutexGuard<'static, Pipe> {
    let began = Instant::now();
    while !done(&pipe) {
        let (back, out) = MOVED.wait_timeout(pipe, Duration::from_secs(2)).unwrap_or_else(|e| e.into_inner());
        pipe = back;
        if out.timed_out() && !done(&pipe) {
            tracing::warn!(
                waited_ms = began.elapsed().as_millis() as u64,
                packets = pipe.items.len(),
                sending = pipe.sending.is_some(),
                "the preparing thread still waits for the sending thread: {what} (VICTORY_PIPE)"
            );
        }
    }
    pipe
}

/// Waits until everything sealed has been sent, for `why` (one of the
/// `WHY_` places or the `DRAIN_` ones). Not on the sending thread, and never
/// with the submission lock held.
pub(crate) fn drain(why: usize) {
    if !on() || SENDER.with(Cell::get) {
        return;
    }
    let pipe = pipe();
    let idle = |p: &Pipe| p.items.is_empty() && p.sending.is_none();
    if idle(&pipe) {
        return;
    }
    let began = Instant::now();
    drop(wait_until(pipe, "a drain", idle));
    let us = began.elapsed().as_micros() as u64;
    let why = why.min(REASONS - 1);
    DRAINS[why][0].fetch_add(1, Relaxed);
    DRAINS[why][1].fetch_add(us, Relaxed);
    STATS[A_WAIT_US].fetch_add(us, Relaxed);
}

/// A fence signal given while packets are in hand, the last of them `after`
/// (the caller holds the line): the sending thread gives it to the line
/// behind them.
pub(super) fn signal_behind(fence: usize, value: u64, after: u64) {
    pipe().items.push_back(Item::Signal(fence, value, after));
    MOVED.notify_all();
}

/// A sealed packet, from the preparing thread (holding the preparing lock):
/// into the line ([`super::Line::packed`]) and to the sending thread.
pub(super) fn put(host: &Host, packet: Packet) {
    let alone = packet.sealed.alone || packet.sealed.card.as_ref().is_some_and(|c| c.from_sides);
    let sealed = &packet.sealed;
    let ranges: Vec<(usize, usize)> = sealed
        .back
        .iter()
        .flat_map(|(_, ranges)| ranges.iter().copied())
        .chain(sealed.texture_back_ranges.iter().copied())
        .collect();
    let view = Packed {
        seq: sealed.seq,
        ranges: ranges.clone(),
        copied: sealed.own.as_ref().map(super::card_steps::Taken::copied_ranges).unwrap_or_default(),
        writes: sealed.writes.clone(),
    };
    {
        let mut line = super::line();
        // (Whole for `lazy`'s narrowed form too: packets are not narrowed.)
        if super::lazy::narrow() {
            super::join_ranges(&mut line.narrow, ranges.iter().copied());
        }
        super::join_ranges(&mut line.written, ranges);
        line.packed.push(view);
        let mut pipe = pipe();
        pipe.items.push_back(Item::Packet(packet));
        if mode() == 1 && !pipe.started {
            pipe.started = true;
            if let Err(e) = std::thread::Builder::new().name("victory-send".into()).spawn(serve) {
                super::fail(format_args!("no thread to send prepared submissions (VICTORY_PIPE=1): {e}"));
            }
        }
    }
    STATS[SEALED].fetch_add(1, Relaxed);
    MOVED.notify_all();
    if mode() == 2 {
        // Sent now, by this thread, as the sending thread would.
        let was = super::stages::role_as(1);
        SENDER.with(|s| s.set(true));
        loop {
            // (The pipe's lock is not held while it is sent.)
            let item = take(&mut pipe());
            let Some(item) = item else {
                break;
            };
            send(host, item);
        }
        SENDER.with(|s| s.set(false));
        super::stages::role_as(was);
        return;
    }
    if alone {
        drain(DRAIN_ALONE);
        return;
    }
    let mut pipe = pipe();
    let packets = |p: &Pipe| p.items.iter().filter(|i| matches!(i, Item::Packet(_))).count();
    if packets(&pipe) > DEPTH {
        let began = Instant::now();
        pipe = wait_until(pipe, "room in the line", |p| packets(p) <= DEPTH);
        let us = began.elapsed().as_micros() as u64;
        FULL[0].fetch_add(1, Relaxed);
        FULL[1].fetch_add(us, Relaxed);
        STATS[A_WAIT_US].fetch_add(us, Relaxed);
    }
    drop(pipe);
}

/// The first item, now the sending thread's.
fn take(pipe: &mut Pipe) -> Option<Item> {
    let item = pipe.items.pop_front()?;
    pipe.sending = Some(match &item {
        Item::Packet(p) => p.sealed.ids.clone(),
        Item::Signal(..) => Vec::new(),
    });
    Some(item)
}

fn send(host: &Host, item: Item) {
    match item {
        Item::Packet(packet) => {
            let began = Instant::now();
            host.send_packet(packet);
            STATS[SENT].fetch_add(1, Relaxed);
            STATS[B_US].fetch_add(began.elapsed().as_micros() as u64, Relaxed);
        }
        Item::Signal(fence, value, after) => {
            let line = super::line();
            if line.packed.iter().any(|p| p.seq <= after) {
                STATS[EARLY].fetch_add(1, Relaxed);
            }
            if !super::late_signal_now(line, fence, value) {
                crate::fence::set(fence as crate::object::This, value);
            }
        }
    }
    pipe().sending = None;
    MOVED.notify_all();
}

fn serve() {
    crate::cores::raise("victory-send");
    crate::cores::keep_on_fast_cores("victory-send");
    super::stages::role_as(1);
    SENDER.with(|s| s.set(true));
    let Some(host) = super::host() else {
        return;
    };
    loop {
        let item = {
            let mut pipe = pipe();
            let began = Instant::now();
            while pipe.items.is_empty() {
                pipe = MOVED.wait(pipe).unwrap_or_else(|e| e.into_inner());
            }
            STATS[B_IDLE_US].fetch_add(began.elapsed().as_micros() as u64, Relaxed);
            take(&mut pipe)
        };
        if let Some(item) = item {
            send(host, item);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{DRAIN_NAMES, REASONS};

    /// Every reason a drain is counted under has a name, the `WHY_` places
    /// of a wait for flights among them.
    #[test]
    fn every_drain_reason_is_named() {
        for why in [
            super::super::WHY_SYNC,
            super::super::WHY_VALUE,
            super::super::WHY_STALE,
            super::super::WHY_READ,
            super::super::WHY_RUN,
            super::super::WHY_MOST,
            super::super::WHY_WRITES,
            super::super::WHY_FENCE,
            super::DRAIN_SETTLE,
            super::DRAIN_SERIAL,
            super::DRAIN_LANE,
            super::DRAIN_ALONE,
        ] {
            assert!(why < REASONS && !DRAIN_NAMES[why].is_empty(), "reason {why}");
        }
    }
}

/// The time of a preparing ([`super::Host::send_late`]).
pub(super) fn prepared(began: Instant) {
    STATS[A_US].fetch_add(began.elapsed().as_micros() as u64, Relaxed);
}

/// Every second of the frame meter, with that second's frames: every 5 s the
/// line, per frame.
pub(crate) fn line(frames: f64) {
    if !on() {
        return;
    }
    static SINCE: Mutex<Option<(Instant, f64)>> = Mutex::new(None);
    let mut since = SINCE.lock().unwrap_or_else(|e| e.into_inner());
    let now = Instant::now();
    let (then, counted) = (*since).unwrap_or((now, 0.0));
    let counted = counted + frames;
    if now - then < Duration::from_secs(5) {
        *since = Some((then, counted));
        return;
    }
    *since = Some((now, 0.0));
    drop(since);
    let f = counted.max(1.0);
    let n: [u64; 11] = std::array::from_fn(|i| STATS[i].swap(0, Relaxed));
    let full = [0, 1].map(|i| FULL[i].swap(0, Relaxed));
    let mut drains = Vec::new();
    for (i, d) in DRAINS.iter().enumerate() {
        let [times, us] = [0, 1].map(|k| d[k].swap(0, Relaxed));
        if times > 0 {
            drains.push(format!("{} {:.2} ({:.2} ms)", DRAIN_NAMES[i], times as f64 / f, us as f64 / 1e3 / f));
        }
    }
    let ms = |us: u64| us as f64 / 1e3 / f;
    let rebuilds = n[REBUILDS].max(1) as f64;
    tracing::info!(
        "submissions as packets per frame (VICTORY_PIPE={}): {:.1} sealed, {:.1} sent; preparing {:.1} ms, sending {:.1} ms; the preparing \
         thread waited {:.1} ms for the sending thread ({:.2} times for room, {:.1} ms), the sending thread {:.1} ms for packets; drains: {}; \
         rebuilds of what flights write {:.1}, with {:.2} packets and {:.1} ranges in hand each; must be 0: signals before their packet {}, \
         lists reused while in hand {}",
        mode(),
        n[SEALED] as f64 / f,
        n[SENT] as f64 / f,
        ms(n[A_US]),
        ms(n[B_US]),
        ms(n[A_WAIT_US]),
        full[0] as f64 / f,
        ms(full[1]),
        ms(n[B_IDLE_US]),
        if drains.is_empty() { "none".to_owned() } else { drains.join(", ") },
        n[REBUILDS] as f64 / f,
        n[IN_HAND] as f64 / rebuilds,
        n[RANGES] as f64 / rebuilds,
        n[EARLY],
        n[REUSED],
    );
}
