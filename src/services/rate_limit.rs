use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Fixed-window, in-memory rate limiter keyed by client IP.
///
/// Used for the unauthenticated login / register endpoints to slow down
/// password guessing. State is per process (not shared between instances).
pub struct RateLimiter {
    max_per_window: u32,
    window: Duration,
    state: Mutex<HashMap<IpAddr, (u32, Instant)>>,
}

/// Entries are pruned once the map grows past this size.
const PRUNE_THRESHOLD: usize = 10_000;

impl RateLimiter {
    pub fn new(max_per_window: u32, window: Duration) -> Self {
        Self {
            max_per_window,
            window,
            state: Mutex::new(HashMap::new()),
        }
    }

    /// Record an attempt from `key`; returns `false` if it exceeds the limit.
    pub fn check(&self, key: IpAddr) -> bool {
        let now = Instant::now();
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());

        if state.len() > PRUNE_THRESHOLD {
            let window = self.window;
            state.retain(|_, (_, start)| now.duration_since(*start) < window);
        }

        let entry = state.entry(key).or_insert((0, now));
        if now.duration_since(entry.1) >= self.window {
            *entry = (0, now);
        }
        if entry.0 >= self.max_per_window {
            return false;
        }
        entry.0 += 1;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_per_key_and_resets_after_window() {
        let limiter = RateLimiter::new(2, Duration::from_millis(50));
        let a: IpAddr = "10.0.0.1".parse().unwrap();
        let b: IpAddr = "10.0.0.2".parse().unwrap();

        assert!(limiter.check(a));
        assert!(limiter.check(a));
        assert!(!limiter.check(a));
        assert!(limiter.check(b), "other clients are not affected");

        std::thread::sleep(Duration::from_millis(60));
        assert!(limiter.check(a), "window expired");
    }
}
