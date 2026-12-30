//! External IP: the app's only outside request. Ephemeral session (no cache, no cookies), 5 s timeout,
//! reply accepted only if it parses as an IP address. Called only while the Network popup is open.
use objc2_foundation::{NSData, NSError, NSURL, NSURLResponse, NSURLSession, NSURLSessionConfiguration, NSString};
use std::net::IpAddr;

const ENDPOINTS: [&str; 2] = ["https://api.ipify.org", "https://icanhazip.com"];

pub fn parse(body: &[u8]) -> Option<String> {
    let s = std::str::from_utf8(body).ok()?.trim();
    (s.len() <= 45).then_some(())?;
    s.parse::<IpAddr>().ok().map(|ip| ip.to_string())
}

pub fn fetch() {
    fetch_from(0);
}

fn fetch_from(i: usize) {
    let Some(endpoint) = ENDPOINTS.get(i) else {
        deliver(None);
        return;
    };
    let cfg = NSURLSessionConfiguration::ephemeralSessionConfiguration();
    cfg.setTimeoutIntervalForRequest(5.0);
    cfg.setTimeoutIntervalForResource(5.0);
    cfg.setHTTPCookieStorage(None);
    cfg.setURLCache(None);
    let session = NSURLSession::sessionWithConfiguration(&cfg);
    let Some(url) = NSURL::URLWithString(&NSString::from_str(endpoint)) else { return };
    let block = block2::RcBlock::new(move |data: *mut NSData, _resp: *mut NSURLResponse, err: *mut NSError| {
        let ip = if err.is_null() && !data.is_null() { parse(unsafe { (*data).to_vec() }.as_slice()) } else { None };
        // The completion runs on a background queue; hand the result to the main thread.
        let main = move || match ip {
            Some(ip) => deliver(Some(ip)),
            None => fetch_from(i + 1),
        };
        crate::on_main(main);
    });
    let task = unsafe { session.dataTaskWithURL_completionHandler(&url, &block) };
    task.resume();
    session.finishTasksAndInvalidate();
}

fn deliver(ip: Option<String>) {
    crate::state_mut(|s| s.external_ip = Some(ip.unwrap_or_else(|| "Unavailable".into())));
    crate::app::with(|a| a.refresh_popup());
}

#[cfg(test)]
mod tests {
    use super::parse;
    #[test]
    fn validates_replies() {
        assert_eq!(parse(b"203.0.113.7\n").as_deref(), Some("203.0.113.7"));
        assert_eq!(parse(b"2001:db8::1").as_deref(), Some("2001:db8::1"));
        assert_eq!(parse(b"<html>nope</html>"), None);
        assert_eq!(parse(b""), None);
        assert_eq!(parse(&[0xff, 0xfe]), None);
    }
}
