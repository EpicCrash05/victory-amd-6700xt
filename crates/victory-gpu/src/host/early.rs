//! The next submission's write-watch asking made beside the submitting thread
//! (`VICTORY_TWO_STAGE=1`; off unless set, and then nothing here runs).
//!
//! What was asked for was the submitting thread cut in two, the preparing of
//! submission N+1 beside the sending of N. What of it is sound with a short
//! argument is this part: the asking of N+1 (about 6 ms of ~67 a frame) is
//! made by a thread of ours while the submitting thread still does what is
//! left of N after its refreshes (snapshots, copies in the card's memory, the
//! heaps' records, sending, the waits at its end; about 15 ms). The rest of
//! N+1's preparing stays behind N, on the submitting thread:
//!
//! - planning the steps done on the card and the wait for flights read
//!   `line().written` and the flights' copies, which N joins only once it is
//!   sent (`Host::send_late`; the relay rebuilds `written` from the flights in
//!   the line, so it cannot be told earlier);
//! - the title's bytes under flights' writes and the refreshes write the
//!   copies' CPU sides, which N's `card_before` takes from (`card_dirty` takes
//!   every copy's changed runs, whoever changed them), and they count
//!   `Shadow::writing` for the submission in `shadow::preparing`;
//! - the sweep needs nothing of ours in hand.
//!
//! The hand-off. Lane (`crate::queue::behind`), before it gives the host
//! submission N: if the next entry of N's queue is a submission with nothing
//! in front of it ([`offer`]), the spans its lists refresh are taken (on the
//! submitting thread, under the line's lock: the lists are still the title's
//! as given). Host, after N's asking ended ([`release`], at the end of its
//! refreshes): this module's thread asks about those spans and lets that
//! asking stand ([`crate::watch::ask_early`]). Host, at N+1's gathering
//! ([`take`]): waits for that thread, and uses the asking only if every list
//! of N+1 (its own steps' list aside) was in what was offered and no wait for
//! flights came in front of the asking ([`crate::watch::ask_once_on`] says
//! why that is the same as asking then); else it asks as before.
//!
//! This thread asks only between a submission's [`release`] and the next
//! one's [`take`], which waits for it: no submission's own asking stands
//! meanwhile (the last ended at its release, the next begins after its take).
//! Locks: the submitting thread takes the line's lock, then [`STATE`] (offer);
//! [`STATE`] alone (release, take); this thread [`STATE`] alone, then what any
//! asking takes (the asked ranges, the journal). The submitting thread waits
//! for this thread holding the submission lock and the heaps' round, neither of
//! which an asking takes; it waited for the same askings itself before.

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Condvar, Mutex};
use std::time::Instant;

use super::HostList;

/// Read once: `VICTORY_TWO_STAGE=1`, with one asking a submission and
/// without renderer port #7.
pub(crate) fn on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        std::env::var_os("VICTORY_TWO_STAGE").is_some_and(|v| v == "1")
            && crate::watch::once()
            && !crate::watch::port_journal()
            // (Its argument holds for one thread doing all of a submission.)
            && !super::pipe::on()
    })
}

/// The lists of a submission (by [`super::rec::Rec::id`]) and the spans they refresh.
struct Ticket {
    ids: Vec<usize>,
    ranges: Vec<(usize, usize)>,
}

struct State {
    /// Offered for the submission after the one being done.
    offered: Option<Ticket>,
    /// Given to the thread, which asks about it.
    asking: Option<Ticket>,
    /// What it asked: the lists, and the standing asking's token (none:
    /// refused).
    ready: Option<(Vec<usize>, Option<u64>)>,
    started: bool,
}

static STATE: Mutex<State> = Mutex::new(State { offered: None, asking: None, ready: None, started: false });
static MOVED: Condvar = Condvar::new();

/// Since the last line: offered, asked, refused (an asking stood), taken,
/// not taken (other lists, or the asking stood no more), asked anew after a
/// wait for flights, microseconds of this thread's askings, microseconds the
/// submitting thread waited for it.
static STATS: [AtomicU64; 8] = [const { AtomicU64::new(0) }; 8];
const OFFERED: usize = 0;
const ASKED: usize = 1;
const REFUSED: usize = 2;
const TAKEN: usize = 3;
const NOT_TAKEN: usize = 4;
const AGAIN: usize = 5;
const ASK_US: usize = 6;
const WAIT_US: usize = 7;

/// The lists of `runs`, by name.
fn ids(runs: &[&HostList]) -> Vec<usize> {
    let mut ids: Vec<usize> = runs.iter().map(|l| l.list.id()).collect();
    ids.sort_unstable();
    ids
}

/// The lane, on the submitting thread, before it gives the host the
/// submission ahead of `runs`: `runs` are the next of that queue, and nothing
/// stands in front of them.
pub(crate) fn offer(runs: &[&HostList]) {
    if !on() || runs.is_empty() {
        return;
    }
    let ticket = Ticket { ids: ids(runs), ranges: super::ask_spans(runs) };
    STATS[OFFERED].fetch_add(1, Relaxed);
    STATE.lock().unwrap_or_else(|e| e.into_inner()).offered = Some(ticket);
}

/// A submission's asking ended (its refreshes are done): what was offered is
/// asked about now, beside.
pub(crate) fn release() {
    if !on() {
        return;
    }
    let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
    // (One given already is asked for; a second waits for the next release.)
    if state.asking.is_some() {
        return;
    }
    let Some(ticket) = state.offered.take() else {
        return;
    };
    state.ready = None;
    state.asking = Some(ticket);
    if !state.started {
        state.started = true;
        let _ = std::thread::Builder::new().name("victory-ask-next".into()).spawn(serve);
    }
    drop(state);
    MOVED.notify_all();
}

fn serve() {
    loop {
        let ticket = {
            let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                if let Some(ticket) = state.asking.as_ref() {
                    break Ticket { ids: ticket.ids.clone(), ranges: ticket.ranges.clone() };
                }
                state = MOVED.wait(state).unwrap_or_else(|e| e.into_inner());
            }
        };
        let began = Instant::now();
        let token = crate::watch::ask_beside(&ticket.ranges);
        STATS[ASK_US].fetch_add(began.elapsed().as_micros() as u64, Relaxed);
        STATS[if token.is_some() { ASKED } else { REFUSED }].fetch_add(1, Relaxed);
        let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
        state.asking = None;
        state.ready = Some((ticket.ids, token));
        drop(state);
        MOVED.notify_all();
    }
}

/// At a submission's gathering, before its asking: the token of the asking
/// made for it beside, if it may stand for it. `runs` are the title's lists
/// of it (not the list of its steps done on the card); `waited`: a wait for
/// flights came since the submission was taken (what they landed was written
/// after that asking). Waits for this thread meanwhile.
pub(crate) fn take(runs: &[&HostList], waited: bool) -> Option<u64> {
    if !on() {
        return None;
    }
    let began = Instant::now();
    let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
    while state.asking.is_some() {
        state = MOVED.wait(state).unwrap_or_else(|e| e.into_inner());
    }
    let ready = state.ready.take();
    drop(state);
    STATS[WAIT_US].fetch_add(began.elapsed().as_micros() as u64, Relaxed);
    let (offered, token) = ready?;
    let token = token?;
    if waited {
        STATS[AGAIN].fetch_add(1, Relaxed);
        return None;
    }
    // Every list of the submission among those asked for (sorted both).
    if !ids(runs).iter().all(|id| offered.binary_search(id).is_ok()) {
        STATS[NOT_TAKEN].fetch_add(1, Relaxed);
        return None;
    }
    Some(token)
}

/// [`crate::watch::ask_once_on`] said whether the token was still good.
pub(crate) fn taken(yes: bool) {
    if on() {
        STATS[if yes { TAKEN } else { NOT_TAKEN }].fetch_add(1, Relaxed);
    }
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
    if now - then < std::time::Duration::from_secs(5) {
        *since = Some((then, counted));
        return;
    }
    *since = Some((now, 0.0));
    drop(since);
    let n: [u64; 8] = std::array::from_fn(|i| STATS[i].swap(0, Relaxed));
    let f = counted.max(1.0);
    tracing::info!(
        "the next submission's asking made beside the submitting thread, per frame (VICTORY_TWO_STAGE=1): {:.1} offered, {:.1} asked \
         ({:.2} ms on that thread), {:.1} refused as another asking stood; taken at the next submission {:.1}, not taken {:.1} (other \
         lists or no longer standing), asked anew after a wait for flights {:.1}; the submitting thread waited {:.2} ms for that thread; \
         the submissions that were not offered or not taken asked as before",
        n[OFFERED] as f64 / f,
        n[ASKED] as f64 / f,
        n[ASK_US] as f64 / 1e3 / f,
        n[REFUSED] as f64 / f,
        n[TAKEN] as f64 / f,
        n[NOT_TAKEN] as f64 / f,
        n[AGAIN] as f64 / f,
        n[WAIT_US] as f64 / 1e3 / f,
    );
}
