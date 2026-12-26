use super::limits::{RateLimiter, retry_delay};
use super::{Error, ErrorKind, SearchPage, SearchQuery, WallpaperDetails, json, query};
use crate::http::{HttpError, Request, Transport};
use crate::time::{Cancel, Clock};
use std::sync::Arc;
use std::time::Duration;

/// The root of the wallhaven API.
pub const API_BASE: &str = "https://wallhaven.cc/api/v1/";

const ATTEMPT_TIMEOUT: Duration = Duration::from_secs(20);
const MAX_RETRIES: u32 = 2;

/// Returns the user's API key, or `None` when there is none.
pub type ApiKeySource = Arc<dyn Fn() -> Option<String> + Send + Sync>;

/// Reads wallpapers from the wallhaven API. Calls block, so they belong on worker threads.
///
/// Every attempt waits for the shared rate limiter and may take 20 s. A 429 is retried up to two times after the
/// delay the server asks for; neither wait counts against the timeout.
pub struct Client {
    transport: Arc<dyn Transport>,
    clock: Arc<dyn Clock>,
    limiter: RateLimiter,
    key: ApiKeySource,
}

impl Client {
    /// Creates a client.
    pub fn new(transport: Arc<dyn Transport>, clock: Arc<dyn Clock>, key: ApiKeySource) -> Self {
        Self { transport, limiter: RateLimiter::new(clock.clone()), clock, key }
    }

    /// Runs a search and returns one page of results.
    pub fn search(&self, query: &SearchQuery, cancel: &Cancel) -> Result<SearchPage, Error> {
        json::parse_search(&self.get(&query.to_url(), cancel)?)
    }

    /// Fetches a wallpaper's tags and uploader.
    pub fn details(&self, id: &str, cancel: &Cancel) -> Result<WallpaperDetails, Error> {
        json::parse_details(&self.get(&format!("w/{}", query::escape(id)), cancel)?)
    }

    fn get(&self, relative: &str, cancel: &Cancel) -> Result<Vec<u8>, Error> {
        let cancelled = || Error::new(ErrorKind::Cancelled, "The request was cancelled.");
        let mut attempt = 0;
        loop {
            if !self.limiter.acquire(cancel) {
                return Err(cancelled());
            }
            let key = (self.key)().map(|k| k.trim().to_owned()).filter(|k| !k.is_empty());
            let request = Request {
                url: format!("{API_BASE}{relative}"),
                headers: key.map(|k| ("X-API-Key", k)).into_iter().collect(),
                timeout: ATTEMPT_TIMEOUT,
            };
            let mut body = Vec::new();
            let response = self.transport.get(&request, &mut body, cancel).map_err(|e| match e {
                HttpError::Cancelled => cancelled(),
                HttpError::Timeout => Error::new(ErrorKind::Network, "The wallhaven request timed out."),
                HttpError::Network(m) => Error::new(ErrorKind::Network, format!("wallhaven could not be reached: {m}")),
                HttpError::Sink(e) => Error::new(ErrorKind::Network, format!("Reading the response failed: {e}")),
            })?;
            if response.status == 429 && attempt < MAX_RETRIES {
                attempt += 1;
                let delay = retry_delay(response.retry_after.as_deref(), &*self.clock);
                if !self.clock.sleep(delay, cancel) {
                    return Err(cancelled());
                }
                continue;
            }
            return match response.status {
                200..300 => Ok(body),
                401 | 403 => Err(Error::new(ErrorKind::Unauthorized, "wallhaven rejected the API key.")),
                404 => Err(Error::new(ErrorKind::NotFound, "The wallpaper was not found on wallhaven.")),
                429 => Err(Error::new(ErrorKind::RateLimited, "wallhaven is rate-limiting requests.")),
                status => Err(Error::new(ErrorKind::Server, format!("wallhaven returned HTTP {status}."))),
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Categories, Purity, Ratio, Sorting};
    use super::*;
    use crate::http::Response;
    use std::collections::VecDeque;
    use std::io::Write;
    use std::sync::Mutex;
    use std::time::{Instant, SystemTime};

    const SEARCH: &str = include_str!("../../tests/fixtures/search.json");
    const DETAILS: &str = include_str!("../../tests/fixtures/wallpaper.json");

    /// Answers requests from a script and records them.
    #[derive(Default)]
    struct Script {
        answers: Mutex<VecDeque<Result<(u16, Option<String>, String), HttpError>>>,
        requests: Mutex<Vec<Request>>,
    }

    impl Transport for Script {
        fn get(&self, request: &Request, sink: &mut dyn Write, _: &Cancel) -> Result<Response, HttpError> {
            self.requests.lock().unwrap().push(request.clone());
            let next = self.answers.lock().unwrap().pop_front();
            let (status, retry_after, body) = next.unwrap_or(Ok((200, None, SEARCH.to_owned())))?;
            if (200..300).contains(&status) {
                sink.write_all(body.as_bytes()).unwrap();
            }
            Ok(Response { status, retry_after })
        }
    }

    /// Time that only passes while something sleeps.
    struct FakeClock {
        start: Instant,
        slept: Mutex<Vec<Duration>>,
    }

    impl Clock for FakeClock {
        fn now(&self) -> Instant {
            self.start + self.slept.lock().unwrap().iter().sum::<Duration>()
        }
        fn utc(&self) -> SystemTime {
            SystemTime::UNIX_EPOCH + Duration::from_secs(784_111_777)
        }
        fn sleep(&self, duration: Duration, cancel: &Cancel) -> bool {
            self.slept.lock().unwrap().push(duration);
            !cancel.is_cancelled()
        }
    }

    struct Fixture {
        script: Arc<Script>,
        clock: Arc<FakeClock>,
        client: Client,
    }

    fn fixture(key: Option<&str>, answers: Vec<Result<(u16, Option<&str>, &str), HttpError>>) -> Fixture {
        let script = Arc::new(Script::default());
        *script.answers.lock().unwrap() = answers
            .into_iter()
            .map(|a| a.map(|(status, retry, body)| (status, retry.map(str::to_owned), body.to_owned())))
            .collect();
        let clock = Arc::new(FakeClock { start: Instant::now(), slept: Mutex::default() });
        let key = key.map(str::to_owned);
        let client = Client::new(script.clone(), clock.clone(), Arc::new(move || key.clone()));
        Fixture { script, clock, client }
    }

    fn query() -> SearchQuery {
        SearchQuery {
            text: None,
            categories: Categories::GENERAL,
            purity: Purity::SFW,
            sorting: Sorting::Hot,
            ratio: Ratio::Any,
            at_least: None,
            color: None,
            page: 1,
            seed: None,
        }
    }

    fn search(f: &Fixture) -> Result<SearchPage, Error> {
        f.client.search(&query(), &Cancel::new())
    }

    #[test]
    fn requests_go_to_the_api() {
        let f = fixture(None, vec![Ok((200, None, SEARCH)), Ok((200, None, DETAILS))]);
        assert!(!search(&f).unwrap().items.is_empty());
        assert!(!f.client.details("a b", &Cancel::new()).unwrap().tags.is_empty());
        let requests = f.script.requests.lock().unwrap();
        assert_eq!(requests[0].url, "https://wallhaven.cc/api/v1/search?categories=100&purity=100&sorting=hot&page=1");
        assert_eq!(requests[1].url, "https://wallhaven.cc/api/v1/w/a%20b");
        assert_eq!(requests[0].timeout, Duration::from_secs(20));
    }

    #[test]
    fn the_key_is_sent_only_when_there_is_one() {
        for (key, sent) in
            [(Some(" abc "), vec![("X-API-Key", "abc".to_owned())]), (Some("  "), vec![]), (None, vec![])]
        {
            let f = fixture(key, vec![]);
            search(&f).unwrap();
            assert_eq!(f.script.requests.lock().unwrap()[0].headers, sent);
        }
    }

    #[test]
    fn statuses_map_to_kinds() {
        for (status, kind) in [
            (401, ErrorKind::Unauthorized),
            (403, ErrorKind::Unauthorized),
            (404, ErrorKind::NotFound),
            (500, ErrorKind::Server),
            (302, ErrorKind::Server),
        ] {
            assert_eq!(search(&fixture(None, vec![Ok((status, None, ""))])).unwrap_err().kind, kind);
        }
    }

    #[test]
    fn transport_failures_map_to_network() {
        for error in [HttpError::Timeout, HttpError::Network("reset".into())] {
            assert_eq!(search(&fixture(None, vec![Err(error)])).unwrap_err().kind, ErrorKind::Network);
        }
        let cancelled = search(&fixture(None, vec![Err(HttpError::Cancelled)]));
        assert_eq!(cancelled.unwrap_err().kind, ErrorKind::Cancelled);
        assert_eq!(search(&fixture(None, vec![Ok((200, None, "{"))])).unwrap_err().kind, ErrorKind::InvalidResponse);
    }

    #[test]
    fn a_429_is_retried_after_the_requested_delay() {
        for (header, delay) in [
            (Some("3"), 3),
            (None, 10),
            (Some("600"), 60),
            (Some("nonsense"), 10),
            (Some("Sun, 06 Nov 1994 08:49:57 GMT"), 20),
            (Some("Sun, 06 Nov 1994 08:49:00 GMT"), 0),
        ] {
            let f = fixture(None, vec![Ok((429, header, "")), Ok((200, None, SEARCH))]);
            search(&f).unwrap();
            assert_eq!(*f.clock.slept.lock().unwrap(), [Duration::from_secs(delay)], "{header:?}");
        }
    }

    #[test]
    fn the_third_429_is_an_error() {
        let f = fixture(None, vec![Ok((429, Some("1"), "")), Ok((429, Some("1"), "")), Ok((429, Some("1"), ""))]);
        assert_eq!(search(&f).unwrap_err().kind, ErrorKind::RateLimited);
        assert_eq!(f.script.requests.lock().unwrap().len(), 3);
    }

    #[test]
    fn the_46th_request_in_a_minute_waits() {
        let f = fixture(None, vec![]);
        for _ in 0..45 {
            search(&f).unwrap();
        }
        assert!(f.clock.slept.lock().unwrap().is_empty());
        search(&f).unwrap();
        assert_eq!(*f.clock.slept.lock().unwrap(), [Duration::from_secs(60)]);
    }

    #[test]
    fn a_cancelled_request_is_not_sent() {
        let f = fixture(None, vec![]);
        let cancel = Cancel::new();
        cancel.cancel();
        assert_eq!(f.client.search(&query(), &cancel).unwrap_err().kind, ErrorKind::Cancelled);
        assert!(f.script.requests.lock().unwrap().is_empty());
    }
}
