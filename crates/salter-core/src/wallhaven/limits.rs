use crate::time::{Cancel, Clock};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const TOKENS: u32 = 45;
const PERIOD: Duration = Duration::from_secs(60);
const DEFAULT_RETRY: Duration = Duration::from_secs(10);
const MAX_RETRY: Duration = Duration::from_secs(60);

/// Allows 45 requests per minute, wallhaven's documented limit; further ones wait for the next minute.
pub struct RateLimiter {
    clock: Arc<dyn Clock>,
    state: Mutex<(u32, Instant)>,
}

impl RateLimiter {
    /// Creates a limiter with all requests available.
    pub fn new(clock: Arc<dyn Clock>) -> Self {
        let now = clock.now();
        Self { clock, state: Mutex::new((TOKENS, now)) }
    }

    /// Waits until a request may be sent. Returns `false` if cancelled first.
    pub fn acquire(&self, cancel: &Cancel) -> bool {
        loop {
            if cancel.is_cancelled() {
                return false;
            }
            let wait = {
                let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
                let now = self.clock.now();
                if now.duration_since(state.1) >= PERIOD {
                    *state = (TOKENS, now);
                }
                if state.0 > 0 {
                    state.0 -= 1;
                    return true;
                }
                PERIOD - now.duration_since(state.1)
            };
            if !self.clock.sleep(wait, cancel) {
                return false;
            }
        }
    }
}

/// How long to wait after a 429: the `Retry-After` header as seconds or a date, 10 s when absent, at most 60 s.
pub(super) fn retry_delay(header: Option<&str>, clock: &dyn Clock) -> Duration {
    let delay = header.and_then(|text| {
        text.trim().parse::<u64>().map(Duration::from_secs).ok().or_else(|| {
            crate::time::parse_http_date(text).map(|date| date.duration_since(clock.utc()).unwrap_or_default())
        })
    });
    delay.unwrap_or(DEFAULT_RETRY).min(MAX_RETRY)
}
