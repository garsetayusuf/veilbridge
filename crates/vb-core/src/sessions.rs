//! Sessions the daemon has served, for the dashboard's Sessions screen.
//!
//! Bounded and in memory only: the newest [`SESSION_CAP`] sessions by last request,
//! with the least recently seen evicted first. Nothing is persisted, so a daemon
//! restart starts the list over.

use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

use vb_ipc::SessionView;

/// How many sessions are kept. Older ones are evicted, least recently seen first.
pub const SESSION_CAP: usize = 100;

/// Now in unix seconds; 0 before the epoch rather than a panic.
pub(crate) fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[derive(Clone, Debug)]
struct Seen {
    project: String,
    first_seen: u64,
    last_seen: u64,
    requests: u64,
}

/// Session id -> what was seen. See the module docs for the bound.
#[derive(Debug, Default)]
pub struct Sessions {
    seen: HashMap<String, Seen>,
}

impl Sessions {
    /// Count one Sanitize, Exec or Display request for `session` in `project`.
    pub fn record(&mut self, session: &str, project: &str, now: u64) {
        if let Some(seen) = self.seen.get_mut(session) {
            seen.project = project.to_string();
            seen.last_seen = now;
            seen.requests = seen.requests.saturating_add(1);
            return;
        }
        if self.seen.len() >= SESSION_CAP {
            // Least recently seen goes first; the id breaks a same-second tie.
            let oldest = self
                .seen
                .iter()
                .min_by(|a, b| a.1.last_seen.cmp(&b.1.last_seen).then_with(|| a.0.cmp(b.0)))
                .map(|(id, _)| id.clone());
            if let Some(oldest) = oldest {
                self.seen.remove(&oldest);
            }
        }
        self.seen.insert(
            session.to_string(),
            Seen {
                project: project.to_string(),
                first_seen: now,
                last_seen: now,
                requests: 1,
            },
        );
    }

    /// Newest first by last request.
    pub fn list(&self) -> Vec<SessionView> {
        let mut out: Vec<SessionView> = self
            .seen
            .iter()
            .map(|(session, seen)| SessionView {
                session: session.clone(),
                project: seen.project.clone(),
                first_seen: seen.first_seen,
                last_seen: seen.last_seen,
                requests: seen.requests,
            })
            .collect();
        out.sort_by(|a, b| {
            b.last_seen
                .cmp(&a.last_seen)
                .then_with(|| a.session.cmp(&b.session))
        });
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_sessions_in_two_projects_keep_their_own_rows_newest_first() {
        let mut s = Sessions::default();
        s.record("s1", "/p1", 10);
        s.record("s2", "/p2", 20);
        let rows = s.list();
        assert_eq!(rows.len(), 2);
        assert_eq!(
            (rows[0].session.as_str(), rows[0].project.as_str()),
            ("s2", "/p2")
        );
        assert_eq!(
            (rows[1].session.as_str(), rows[1].project.as_str()),
            ("s1", "/p1")
        );
        assert!(
            rows.iter()
                .all(|r| r.requests == 1 && r.first_seen == r.last_seen)
        );
    }

    #[test]
    fn counts_grow_and_first_seen_stays() {
        let mut s = Sessions::default();
        s.record("s1", "/p1", 10);
        s.record("s1", "/p1", 30);
        s.record("s1", "/p1", 40);
        let row = &s.list()[0];
        assert_eq!((row.requests, row.first_seen, row.last_seen), (3, 10, 40));
        assert_eq!(s.list().len(), 1, "same session, same row");
    }

    #[test]
    fn a_third_projects_request_updates_its_own_row() {
        let mut s = Sessions::default();
        s.record("s1", "/p1", 10);
        s.record("s2", "/p2", 20);
        s.record("s3", "/p3", 30);
        let rows = s.list();
        assert_eq!(rows.len(), 3);
        assert_eq!(
            (rows[0].session.as_str(), rows[0].project.as_str()),
            ("s3", "/p3")
        );
        // The others did not move or grow.
        assert!(
            rows[1..]
                .iter()
                .all(|r| r.requests == 1 && r.last_seen < 30)
        );
        // A repeat from another project is still the same session row, now on the new project.
        s.record("s1", "/p3", 40);
        let s1 = s.list().into_iter().find(|r| r.session == "s1").unwrap();
        assert_eq!(
            (
                s1.project.as_str(),
                s1.requests,
                s1.first_seen,
                s1.last_seen
            ),
            ("/p3", 2, 10, 40)
        );
    }

    #[test]
    fn the_cap_evicts_the_least_recently_seen() {
        let mut s = Sessions::default();
        for i in 0..SESSION_CAP as u64 {
            s.record(&format!("s{i}"), "/p", i);
        }
        // Touch the oldest so insertion order and recency disagree.
        s.record("s0", "/p", 1000);
        s.record("s100", "/p", 1001);
        let rows = s.list();
        assert_eq!(rows.len(), SESSION_CAP);
        assert!(
            rows.iter().any(|r| r.session == "s0"),
            "the touched session survives"
        );
        assert!(
            !rows.iter().any(|r| r.session == "s1"),
            "the least recently seen is evicted"
        );
        assert!(rows.iter().any(|r| r.session == "s100"));
    }
}
