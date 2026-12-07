//! Tests of the per-range mapping locks (`VICTORY_MAPPING_RANGES=1`), from
//! SovietBearz0r's a160a21 (rgroenewoudt/ReVIctory). Those of the journal run
//! only with the switch set: `VICTORY_MAPPING_RANGES=1 cargo test -p victory-gpu mapping_range`.

#[cfg(test)]
mod mapping_range_tests {
    use super::super::{
        by_range, ranges_value, reading, remapping, spans, title_memory_reading_of,
        title_memory_reading_now_of, title_memory_remapping_of, title_memory_remapping_of_ranges, PAGE,
    };
    use std::ffi::OsStr;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, mpsc};
    use std::time::Duration;

    /// The tests here share the journal: one at a time.
    fn one_test_at_a_time() -> std::sync::MutexGuard<'static, ()> {
        static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
        ONE.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Addresses only these tests hold, each test its own (nothing is read
    /// there: the journal is only told of them).
    const HERE: usize = 0x7e00_0000_0000;

    /// Only `VICTORY_MAPPING_RANGES=1` turns the range locks on (off until
    /// measured here).
    #[test]
    fn only_one_turns_the_range_locks_on() {
        assert!(!ranges_value(None));
        for value in ["", "0", "true", "yes", "2"] {
            assert!(!ranges_value(Some(OsStr::new(value))), "{value:?}");
        }
        assert!(ranges_value(Some(OsStr::new("1"))));
    }

    /// A read of some bytes and a change of mapping that touches them wait
    /// for each other; each begins as soon as the other lets go.
    #[test]
    fn reads_and_remappings_of_the_same_bytes_wait_for_each_other() {
        let _one = one_test_at_a_time();
        if !by_range() {
            return; // VICTORY_MAPPING_RANGES=0: one lock over all of it
        }
        let at = HERE + 40 * PAGE;
        // A read holds; the change does not begin until it lets go.
        let reading = title_memory_reading_of(at + PAGE / 2, PAGE);
        let (began, wait) = mpsc::channel();
        let (done, finished) = mpsc::channel();
        let change = std::thread::spawn(move || {
            began.send(()).unwrap();
            let _changing = title_memory_remapping_of(at + PAGE, PAGE);
            done.send(()).unwrap();
        });
        wait.recv().unwrap();
        assert_eq!(
            finished.recv_timeout(Duration::from_millis(200)),
            Err(mpsc::RecvTimeoutError::Timeout),
            "the mapping changed under a read in place"
        );
        drop(reading);
        finished.recv_timeout(Duration::from_secs(10)).unwrap();
        change.join().unwrap();
        // A change holds; the read does not begin until it is done.
        let (began, wait) = mpsc::channel();
        let (done, finished) = mpsc::channel();
        let changing = title_memory_remapping_of(at, PAGE);
        let reader = std::thread::spawn(move || {
            began.send(()).unwrap();
            let _reading = title_memory_reading_of(at + PAGE / 2, PAGE);
            done.send(()).unwrap();
        });
        wait.recv().unwrap();
        assert_eq!(
            finished.recv_timeout(Duration::from_millis(200)),
            Err(mpsc::RecvTimeoutError::Timeout),
            "a read in place began during a change of mapping"
        );
        drop(changing);
        finished.recv_timeout(Duration::from_secs(10)).unwrap();
        reader.join().unwrap();
    }

    /// Reads and changes whose bytes do not meet do not wait for each other,
    /// and a change waiting for a read keeps new reads of its bytes out (but
    /// not of others).
    #[test]
    fn reads_and_remappings_of_other_bytes_go_on() {
        let _one = one_test_at_a_time();
        if !by_range() {
            return; // VICTORY_MAPPING_RANGES=0: one lock over all of it
        }
        let at = HERE + 16 * PAGE;
        let reading = title_memory_reading_of(at, PAGE);
        // Another page changes while the read is under way, and another read
        // goes on while that change is.
        let (done, finished) = mpsc::channel();
        std::thread::spawn(move || {
            let changing = title_memory_remapping_of(at + PAGE, PAGE);
            let (read, was_read) = mpsc::channel();
            std::thread::spawn(move || {
                let _reading = title_memory_reading_of(at + 2 * PAGE, PAGE);
                read.send(()).unwrap();
            });
            let other = was_read.recv_timeout(Duration::from_secs(10)).is_ok();
            drop(changing);
            done.send(other).unwrap();
        });
        assert_eq!(
            finished.recv_timeout(Duration::from_secs(10)),
            Ok(true),
            "kept apart though their bytes do not meet"
        );
        // A change of the read's page waits, and keeps a new read of its
        // bytes out meanwhile; a read elsewhere is not kept out.
        let changed = Arc::new(AtomicBool::new(false));
        let change = {
            let changed = changed.clone();
            std::thread::spawn(move || {
                let _changing = title_memory_remapping_of(at, PAGE);
                changed.store(true, Ordering::SeqCst);
            })
        };
        let mut waiting = false;
        for _ in 0..1_000_000 {
            if spans().changes.iter().any(|c| c.ranges.iter().any(|&(start, stop)| start == at && stop == at + PAGE)) {
                waiting = true;
                break;
            }
            std::thread::yield_now();
        }
        assert!(waiting, "the change never began waiting for the read");
        assert!(
            title_memory_reading_now_of(at + 8, 8).is_none(),
            "a read began over a change that waits"
        );
        assert!(title_memory_reading_now_of(at + 3 * PAGE, 8).is_some(), "a read of other bytes was kept out");
        std::thread::sleep(Duration::from_millis(50));
        assert!(!changed.load(Ordering::SeqCst), "the mapping changed under a read in place");
        drop(reading);
        change.join().unwrap();
        assert!(changed.load(Ordering::SeqCst));
    }

    /// A change of many ranges at once holds all of them: a read meeting any
    /// waits for it, one meeting none does not.
    #[test]
    fn a_change_of_many_ranges_holds_all_of_them() {
        let _one = one_test_at_a_time();
        if !by_range() {
            return; // VICTORY_MAPPING_RANGES=0: one lock over all of it
        }
        let at = HERE + 100 * PAGE;
        let changing = title_memory_remapping_of_ranges(&[(at, at + PAGE), (at + 2 * PAGE, at + 3 * PAGE)]);
        assert!(title_memory_reading_now_of(at + 8, 8).is_none(), "a read began over the change's bytes");
        assert!(title_memory_reading_now_of(at + 2 * PAGE + 8, 8).is_none(), "a read began over the change's other bytes");
        assert!(title_memory_reading_now_of(at + PAGE, PAGE).is_some(), "a read of other bytes was kept out");
        drop(changing);
        assert!(title_memory_reading_now_of(at + 8, 8).is_some(), "the change's bytes stayed held");
        // The transaction ends in one go: a change of the same bytes now
        // begins, and none of its ranges stays in the journal.
        let changing = title_memory_remapping_of_ranges(&[(at, at + PAGE), (at + 2 * PAGE, at + 3 * PAGE)]);
        let held = spans().changes.iter().filter(|c| c.under_way).count();
        drop(changing);
        assert!(held >= 1);
        assert!(!spans().changes.iter().any(|c| c.ranges.iter().any(|&(start, _)| start == at)), "a change outlived its guard");
    }

    /// A read's and a change's places in the journal go when their guards
    /// drop, whatever the way out ([`Drop`]): bytes read before may be
    /// changed again, and the journal holds nothing of them.
    #[test]
    fn places_go_when_their_guards_drop() {
        let _one = one_test_at_a_time();
        if !by_range() {
            return; // VICTORY_MAPPING_RANGES=0: one lock over all of it
        }
        let at = HERE + 80 * PAGE;
        {
            let _first = title_memory_reading_of(at, PAGE);
            let _second = title_memory_reading_of(at + PAGE, PAGE);
            let _changing = title_memory_remapping_of_ranges(&[(at + 2 * PAGE, at + 3 * PAGE)]);
            assert!(spans().reads.iter().any(|r| r.1 == at), "the read was not in the journal");
            assert!(spans().changes.iter().any(|c| c.ranges.iter().any(|&(start, _)| start == at + 2 * PAGE)));
        }
        assert!(!spans().reads.iter().any(|r| r.1 == at), "the read outlived its guard");
        assert!(
            !spans().changes.iter().any(|c| c.ranges.iter().any(|&(start, _)| start == at + 2 * PAGE)),
            "the change outlived its guard"
        );
        // And a change of those bytes begins at once, with no one waiting.
        let (done, finished) = mpsc::channel();
        let change = std::thread::spawn(move || {
            let _changing = title_memory_remapping_of(at, 3 * PAGE);
            done.send(()).unwrap();
        });
        assert_eq!(finished.recv_timeout(Duration::from_secs(10)), Ok(()), "a read outlived its guard");
        change.join().unwrap();
    }

    /// `VICTORY_MAPPING_RANGES=0`'s one lock over all of title memory still
    /// keeps every read apart from every change, whatever their bytes.
    #[test]
    fn with_the_ranges_off_one_lock_keeps_reads_and_changes_apart() {
        let _one = one_test_at_a_time();
        let at = HERE + 140 * PAGE;
        // A read of one page; a change of another (which a range lock would
        // let through) waits for it.
        let reading = reading(at, at + PAGE, false);
        let (began, wait) = mpsc::channel();
        let (done, finished) = mpsc::channel();
        let change = std::thread::spawn(move || {
            began.send(()).unwrap();
            let _changing = remapping(&[(at + PAGE, at + 2 * PAGE)], false);
            done.send(()).unwrap();
        });
        wait.recv().unwrap();
        assert_eq!(
            finished.recv_timeout(Duration::from_millis(200)),
            Err(mpsc::RecvTimeoutError::Timeout),
            "a change began under a read with the one lock"
        );
        drop(reading);
        finished.recv_timeout(Duration::from_secs(10)).unwrap();
        change.join().unwrap();
    }
}

