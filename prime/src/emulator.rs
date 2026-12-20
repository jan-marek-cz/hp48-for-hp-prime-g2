//! The 48 in real time, and its keys.

use alloc::collections::VecDeque;
use embassy_time::{Duration, Instant};
use hp48_core::{Hp48, KEY_MIN_HOLD, Key, TIME_PER_SECOND};

/// Further behind than this, the 48's time slips instead of catching up.
const MAX_LAG: u64 = TIME_PER_SECOND / 10;

/// The 48 and its time and keys.
pub struct Emulator {
    pub hp: Hp48,
    /// Key changes for the 48, at the 48's time when they are due.
    queue: VecDeque<(u64, Key, bool)>,
    /// When the last key change in the queue is due.
    last_due: u64,
    /// The same for each key.
    key_due: [u64; 49],
    /// How many keys of the Prime (or a finger) hold each key of the 48.
    held: [u8; 49],
    /// The 48's time at some moment of the real time; the time between runs
    /// as long as the 48 keeps up.
    real_start: Instant,
    start: u64,
    /// Until when "too slow" shows.
    behind_until: Instant,
}

fn index(key: Key) -> usize {
    Key::ALL.iter().position(|&k| k == key).unwrap()
}

impl Emulator {
    pub fn new(hp: Hp48) -> Self {
        Self {
            start: hp.time(),
            hp,
            queue: VecDeque::new(),
            last_due: 0,
            key_due: [0; 49],
            held: [0; 49],
            real_start: Instant::now(),
            behind_until: Instant::MIN,
        }
    }

    /// A key of the 48 goes down or up. Each change of a key lasts at least
    /// [`KEY_MIN_HOLD`] of the 48's time, as in Emu48, so that the 48 sees
    /// it; the changes keep their order.
    pub fn key(&mut self, key: Key, down: bool) {
        let i = index(key);
        if down {
            self.held[i] += 1;
            if self.held[i] > 1 {
                return;
            }
        } else {
            if self.held[i] == 0 {
                return;
            }
            self.held[i] -= 1;
            if self.held[i] > 0 {
                return;
            }
        }
        let due = self
            .hp
            .time()
            .max(self.last_due)
            .max(self.key_due[i] + KEY_MIN_HOLD);
        self.last_due = due;
        self.key_due[i] = due;
        self.queue.push_back((due, key, down));
    }

    pub fn release_all_keys(&mut self) {
        self.queue.clear();
        self.held = [0; 49];
        self.hp.release_all_keys();
    }

    /// Run the 48 until its time is the real time, or until `deadline`.
    /// Returns whether it was too slow lately.
    pub fn run(&mut self, now: Instant, deadline: Instant) -> bool {
        let elapsed = (now - self.real_start).as_micros();
        let target =
            self.start + (u128::from(elapsed) * u128::from(TIME_PER_SECOND) / 1_000_000) as u64;
        loop {
            while let Some(&(due, key, down)) = self.queue.front() {
                if due > self.hp.time() {
                    break;
                }
                self.queue.pop_front();
                self.hp.key_event(key, down);
            }
            if self.hp.time() >= target || Instant::now() >= deadline {
                break;
            }
            let stop = self
                .queue
                .front()
                .map_or(target, |&(due, _, _)| due.min(target));
            self.hp.run_until(stop, 4096);
        }
        if target > self.hp.time() + MAX_LAG {
            // The Prime can't keep up (at a high speed): the 48's time slips.
            self.real_start = now;
            self.start = self.hp.time();
            self.behind_until = now + Duration::from_secs(1);
        }
        now < self.behind_until
    }
}
