//! Prometheus text metrics at `GET /v0/metrics`: request counts by route,
//! method and status, and gauges of what the relay holds now. Operator
//! surface, not protocol: the deploy's proxy gates it.

use std::collections::BTreeMap;
use std::sync::Mutex;

/// Requests since start, counted by (route template, method, status). The
/// template (`/mailboxes/{id}/packets`), not the path, so the label set
/// stays small.
#[derive(Default)]
pub struct Requests {
    counts: Mutex<BTreeMap<(String, String, u16), u64>>,
}

impl Requests {
    /// One request: the method is one of the relay's, or `other`, so a
    /// client sending made-up methods cannot grow the map.
    pub fn count(&self, route: &str, method: &str, status: u16) {
        let method = match method {
            "GET" | "POST" | "PUT" | "OPTIONS" | "HEAD" => method.to_owned(),
            _ => "other".to_owned(),
        };
        let mut c = self.counts.lock().unwrap_or_else(|e| e.into_inner());
        *c.entry((route.to_owned(), method, status)).or_insert(0) += 1;
    }

    /// The exposition text: the request counter, the build version, then the
    /// gauges `(name, help, value)`.
    pub fn render(&self, gauges: &[(&str, &str, u64)], version: &str) -> String {
        let mut s = String::from("# TYPE qxp_relay_requests_total counter\n");
        for ((route, method, status), n) in self.counts.lock().unwrap_or_else(|e| e.into_inner()).iter() {
            s.push_str(&format!("qxp_relay_requests_total{{route=\"{}\",method=\"{method}\",status=\"{status}\"}} {n}\n", escape(route)));
        }
        s.push_str("# HELP qxp_relay_build_info The relay's app version.\n# TYPE qxp_relay_build_info gauge\n");
        s.push_str(&format!("qxp_relay_build_info{{version=\"{}\"}} 1\n", escape(version)));
        for (name, help, v) in gauges {
            s.push_str(&format!("# HELP {name} {help}\n# TYPE {name} gauge\n{name} {v}\n"));
        }
        s
    }
}

/// Label value escaping: backslash, double quote, newline.
fn escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n")
}
