//! Probe through the authenticated loopback controller only. A healthy local
//! process alone does not mean that its outbound can still reach the Internet.
use super::{FAIL, Result, Session};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};

const PRIMARY: &str = "https://www.gstatic.com/generate_204";
const SECONDARY: &str = "https://www.cloudflare.com/cdn-cgi/trace";

pub(super) struct Watch {
    // Drop wakes the sleeper. A stale probe never owns a newer session.
    _cancel: mpsc::Sender<()>,
    failed: Arc<AtomicBool>,
}

fn missed(previous: u8, success: bool) -> u8 {
    if success {
        0
    } else {
        previous.saturating_add(1)
    }
}

impl Watch {
    pub(super) fn start(s: &Session) -> Result<Self> {
        let (cancel, rx) = mpsc::channel();
        let failed = Arc::new(AtomicBool::new(false));
        let lost = failed.clone();
        let local = s.http.clone();
        let endpoint = format!("{}/proxies/vpn/delay", s.url);
        let token = s.token.clone();
        std::thread::Builder::new()
            .name("feint-health".into())
            .spawn(move || {
                let probe = |url: &str| {
                    local
                        .get(&endpoint)
                        .bearer_auth(&token)
                        .query(&[("url", url), ("timeout", "3500")])
                        .timeout(Duration::from_secs(5))
                        .send()
                        .is_ok_and(|r| r.status().is_success())
                };
                let mut failures = 0;
                loop {
                    let interval = if cfg!(test) {
                        1
                    } else if failures == 0 {
                        12
                    } else {
                        3
                    };
                    if !matches!(
                        rx.recv_timeout(Duration::from_secs(interval)),
                        Err(mpsc::RecvTimeoutError::Timeout)
                    ) {
                        break;
                    }
                    let ok = probe(PRIMARY) || probe(SECONDARY);
                    failures = missed(failures, ok);
                    if failures >= 3 {
                        lost.store(true, Ordering::Release);
                        break;
                    }
                }
            })
            .map_err(|_| FAIL)?;
        Ok(Self {
            _cancel: cancel,
            failed,
        })
    }
    pub(super) fn failed(&self) -> bool {
        self.failed.load(Ordering::Acquire)
    }
}

#[test]
fn successful_probe_resets_consecutive_failures() {
    let mut count = 0;
    for ok in [false, false, true, false, false] {
        count = missed(count, ok);
        assert!(count < 3);
    }
    assert_eq!(missed(count, false), 3);
}
