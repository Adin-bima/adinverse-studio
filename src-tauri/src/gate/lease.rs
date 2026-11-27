//! Pure lease book: who holds which slot or account set, with expiry.

use super::GateName;
use crate::reminders::store::Origin;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

pub const LEASE_TTL_MS: u64 = 15 * 60_000;
pub const PANE_GONE_GRACE_MS: u64 = 30_000;
/// Pane prefix of a holder that stands in before its pane exists; never reaped as gone.
pub const PENDING_PREFIX: &str = "pending:";

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LeaseHolder {
    pub session: String,
    pub pane: String,
}

impl LeaseHolder {
    pub fn from_origin(o: &Origin) -> Result<Self, String> {
        match (&o.session, &o.pane_id) {
            (Some(session), Some(pane)) => Ok(Self { session: session.clone(), pane: pane.clone() }),
            _ => Err("pemegang tidak diketahui: jalankan dari pane herdr".to_string()),
        }
    }
}

impl fmt::Display for LeaseHolder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.session, self.pane)
    }
}

/// Which kind a lease id denotes, from its prefix (`s` slot, `a` accounts).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdKind {
    Slot,
    Accounts,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum LeaseKind {
    Slot { gate: GateName, slot: u8 },
    Accounts { accounts: BTreeMap<String, String> },
}

impl LeaseKind {
    /// The single place that maps an id prefix to its kind.
    pub fn of_id(id: &str) -> Option<IdKind> {
        let (prefix, rest) = id.split_at_checked(1)?;
        if rest.is_empty() || !rest.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        match prefix {
            "s" => Some(IdKind::Slot),
            "a" => Some(IdKind::Accounts),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LeaseInfo {
    pub id: String,
    pub holder: LeaseHolder,
    #[serde(flatten)]
    pub kind: LeaseKind,
    pub acquired_ms: u64,
    pub expires_ms: u64,
}

impl LeaseInfo {
    /// A slot of an `assistant:*` gate: only the in-app API ends or extends it.
    pub fn is_assistant_slot(&self) -> bool {
        matches!(&self.kind, LeaseKind::Slot { gate, .. } if gate.is_assistant())
    }
}

pub struct LeaseBook<T> {
    next: u64,
    leases: BTreeMap<u64, (LeaseInfo, T)>,
}

impl<T> Default for LeaseBook<T> {
    fn default() -> Self {
        Self { next: 1, leases: BTreeMap::new() }
    }
}

fn key_of(id: &str) -> Option<u64> {
    LeaseKind::of_id(id)?;
    id[1..].parse().ok()
}

impl<T> LeaseBook<T> {
    pub fn insert(&mut self, holder: LeaseHolder, kind: LeaseKind, now_ms: u64, res: T) -> LeaseInfo {
        let n = self.next;
        self.next += 1;
        let prefix = match kind {
            LeaseKind::Slot { .. } => 's',
            LeaseKind::Accounts { .. } => 'a',
        };
        let info = LeaseInfo {
            id: format!("{prefix}{n}"),
            holder,
            kind,
            acquired_ms: now_ms,
            expires_ms: now_ms + LEASE_TTL_MS,
        };
        self.leases.insert(n, (info.clone(), res));
        info
    }

    /// The key of lease `id`, only when `id` is exactly that lease's id (`a1` or `s01` do not
    /// find `s1`).
    fn find(&self, id: &str) -> Option<u64> {
        let key = key_of(id)?;
        self.leases.get(&key).filter(|(info, _)| info.id == id).map(|_| key)
    }

    pub fn get(&self, id: &str) -> Option<&LeaseInfo> {
        self.find(id).map(|key| &self.leases[&key].0)
    }

    fn check(&self, id: &str, holder: &LeaseHolder) -> Result<u64, String> {
        let key = self.find(id).ok_or_else(|| format!("lease {id} tidak dikenal"))?;
        let (info, _) = &self.leases[&key];
        if info.holder != *holder {
            return Err(format!("lease {id} milik pane lain"));
        }
        Ok(key)
    }

    pub fn release(&mut self, id: &str, holder: &LeaseHolder) -> Result<(LeaseInfo, T), String> {
        let key = self.check(id, holder)?;
        Ok(self.leases.remove(&key).expect("checked"))
    }

    pub fn renew(&mut self, id: &str, holder: &LeaseHolder, now_ms: u64) -> Result<LeaseInfo, String> {
        let key = self.check(id, holder)?;
        let (info, _) = self.leases.get_mut(&key).expect("checked");
        info.expires_ms = now_ms + LEASE_TTL_MS;
        Ok(info.clone())
    }

    pub fn touch(&mut self, holder: &LeaseHolder, now_ms: u64) -> usize {
        let mut n = 0;
        for (info, _) in self.leases.values_mut().filter(|(i, _)| i.holder == *holder) {
            info.expires_ms = now_ms + LEASE_TTL_MS;
            n += 1;
        }
        n
    }

    /// Moves lease `id` from `from` to `to`: the grace and the lifetime start over.
    pub fn reassign(&mut self, id: &str, from: &LeaseHolder, to: LeaseHolder, now_ms: u64) -> Result<LeaseInfo, String> {
        let key = self.check(id, from)?;
        let (info, _) = self.leases.get_mut(&key).expect("checked");
        info.holder = to;
        info.acquired_ms = now_ms;
        info.expires_ms = now_ms + LEASE_TTL_MS;
        Ok(info.clone())
    }

    fn drain_where(&mut self, mut pred: impl FnMut(&LeaseInfo) -> bool) -> Vec<(LeaseInfo, T)> {
        let keys: Vec<u64> = self.leases.iter().filter(|(_, (i, _))| pred(i)).map(|(k, _)| *k).collect();
        keys.into_iter().filter_map(|k| self.leases.remove(&k)).collect()
    }

    pub fn expire(&mut self, now_ms: u64) -> Vec<(LeaseInfo, T)> {
        self.drain_where(|i| i.expires_ms <= now_ms && !i.is_assistant_slot())
    }

    pub fn release_holder(&mut self, holder: &LeaseHolder, include_assistant: bool) -> Vec<(LeaseInfo, T)> {
        self.drain_where(|i| i.holder == *holder && (include_assistant || !i.is_assistant_slot()))
    }

    pub fn release_gone(&mut self, session: &str, present: &[String], now_ms: u64) -> Vec<(LeaseInfo, T)> {
        self.drain_where(|i| {
            i.holder.session == session
                && !i.holder.pane.starts_with(PENDING_PREFIX)
                && !present.contains(&i.holder.pane)
                && now_ms.saturating_sub(i.acquired_ms) >= PANE_GONE_GRACE_MS
        })
    }

    pub fn list(&self) -> Vec<LeaseInfo> {
        self.leases.values().map(|(i, _)| i.clone()).collect()
    }

    pub fn sessions(&self) -> BTreeSet<String> {
        self.leases.values().map(|(i, _)| i.holder.session.clone()).collect()
    }

    pub fn held_accounts(&self) -> BTreeSet<(String, String)> {
        self.leases
            .values()
            .filter_map(|(i, _)| match &i.kind {
                LeaseKind::Accounts { accounts } => Some(accounts),
                _ => None,
            })
            .flat_map(|a| a.iter().map(|(p, n)| (p.clone(), n.clone())))
            .collect()
    }

    /// The account this holder has in `pool`, with the id of the lease carrying it.
    pub fn account_of(&self, holder: &LeaseHolder, pool: &str) -> Option<(String, String)> {
        self.leases.values().find_map(|(i, _)| match &i.kind {
            LeaseKind::Accounts { accounts } if i.holder == *holder => {
                accounts.get(pool).map(|a| (a.clone(), i.id.clone()))
            }
            _ => None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(pane: &str) -> LeaseHolder {
        LeaseHolder { session: "kerja".into(), pane: pane.into() }
    }
    fn slot(gate: &str, n: u8) -> LeaseKind {
        LeaseKind::Slot { gate: GateName::parse(gate).unwrap(), slot: n }
    }
    fn acc() -> LeaseKind {
        LeaseKind::Accounts { accounts: BTreeMap::from([("pool".to_string(), "ADMIN1".to_string())]) }
    }

    #[test]
    fn ids_by_kind_and_ttl() {
        let mut b = LeaseBook::<()>::default();
        let a = b.insert(h("p1"), slot("browser", 1), 1000, ());
        let c = b.insert(h("p1"), slot("browser", 2), 1000, ());
        let d = b.insert(h("p1"), acc(), 1000, ());
        assert_eq!((a.id.as_str(), c.id.as_str(), d.id.as_str()), ("s1", "s2", "a3"));
        assert_eq!(a.expires_ms, a.acquired_ms + 900_000);
        assert_eq!(LeaseKind::of_id("s1"), Some(IdKind::Slot));
        assert_eq!(LeaseKind::of_id("a3"), Some(IdKind::Accounts));
        assert_eq!(LeaseKind::of_id("x3"), None);
        assert_eq!(LeaseKind::of_id("s"), None);
    }

    #[test]
    fn release_checks_owner() {
        let mut b = LeaseBook::<()>::default();
        b.insert(h("p1"), slot("browser", 1), 0, ());
        assert_eq!(b.release("s1", &h("p2")).unwrap_err(), "lease s1 milik pane lain");
        assert_eq!(b.release("s9", &h("p1")).unwrap_err(), "lease s9 tidak dikenal");
        assert!(b.release("s1", &h("p1")).is_ok());
        assert!(b.list().is_empty());
    }

    #[test]
    fn id_must_match_the_lease_exactly() {
        let mut b = LeaseBook::<()>::default();
        b.insert(h("p1"), slot("browser", 1), 0, ());
        b.insert(h("p1"), acc(), 0, ());
        for id in ["a1", "s01", "s2", "a02"] {
            assert_eq!(b.release(id, &h("p1")).unwrap_err(), format!("lease {id} tidak dikenal"));
            assert_eq!(b.renew(id, &h("p1"), 5).unwrap_err(), format!("lease {id} tidak dikenal"));
        }
        assert_eq!(b.list().len(), 2);
        assert!(b.release("s1", &h("p1")).is_ok());
        assert!(b.release("a2", &h("p1")).is_ok());
    }

    #[test]
    fn touch_renews_all_of_holder_only() {
        let mut b = LeaseBook::<()>::default();
        b.insert(h("a"), slot("browser", 1), 0, ());
        b.insert(h("a"), acc(), 0, ());
        b.insert(h("b"), slot("browser", 2), 0, ());
        assert_eq!(b.touch(&h("a"), 60_000), 2);
        let l = b.list();
        assert_eq!(l[0].expires_ms, 60_000 + LEASE_TTL_MS);
        assert_eq!(l[1].expires_ms, 60_000 + LEASE_TTL_MS);
        assert_eq!(l[2].expires_ms, LEASE_TTL_MS);
    }

    #[test]
    fn expire_at_boundary() {
        let mut b = LeaseBook::<()>::default();
        let i = b.insert(h("a"), slot("browser", 1), 0, ());
        assert!(b.expire(i.expires_ms - 1).is_empty());
        let gone = b.expire(i.expires_ms);
        assert_eq!(gone.len(), 1);
        assert_eq!(gone[0].0.id, "s1");
    }

    #[test]
    fn release_holder_keeps_assistant() {
        let mut b = LeaseBook::<()>::default();
        b.insert(h("a"), slot("assistant:fe", 1), 0, ());
        b.insert(h("a"), slot("browser", 1), 0, ());
        b.insert(h("a"), acc(), 0, ());
        assert_eq!(b.release_holder(&h("a"), false).len(), 2);
        assert_eq!(b.list().len(), 1);
        assert_eq!(b.release_holder(&h("a"), true).len(), 1);
        assert!(b.list().is_empty());
    }

    #[test]
    fn release_gone_respects_grace_and_session() {
        let mut b = LeaseBook::<()>::default();
        let i = b.insert(h("w1:p2"), slot("browser", 1), 5000, ());
        b.insert(LeaseHolder { session: "lain".into(), pane: "w1:p2".into() }, slot("browser", 2), 5000, ());
        let present = vec!["w1:p1".to_string()];
        assert!(b.release_gone("kerja", &present, i.acquired_ms + 29_999).is_empty());
        let gone = b.release_gone("kerja", &present, i.acquired_ms + 30_000);
        assert_eq!(gone.len(), 1);
        assert_eq!(gone[0].0.id, "s1");
        assert_eq!(b.list().len(), 1);
    }

    #[test]
    fn reassign_moves_and_restarts_grace() {
        let mut b = LeaseBook::<()>::default();
        b.insert(h("A"), slot("assistant:fe", 1), 0, ());
        assert_eq!(b.reassign("s1", &h("C"), h("B"), 10).unwrap_err(), "lease s1 milik pane lain");
        let info = b.reassign("s1", &h("A"), h("B"), 100_000).unwrap();
        assert_eq!(info.holder, h("B"));
        assert_eq!(info.acquired_ms, 100_000);
        assert_eq!(info.expires_ms, 100_000 + LEASE_TTL_MS);
        assert!(b.release_gone("kerja", &[], 100_000 + PANE_GONE_GRACE_MS - 1).is_empty());
        assert_eq!(b.reassign("s1", &h("C"), h("B"), 100_001).unwrap_err(), "lease s1 milik pane lain");
        assert_eq!(b.reassign("s9", &h("B"), h("C"), 100_001).unwrap_err(), "lease s9 tidak dikenal");
    }

    #[test]
    fn pending_holder_is_not_reaped() {
        let mut b = LeaseBook::<()>::default();
        let i = b.insert(h("pending:queue-t1"), slot("assistant:fe", 1), 0, ());
        assert!(b.release_gone("kerja", &[], i.acquired_ms + 60_000).is_empty());
        assert_eq!(b.list().len(), 1);
    }

    #[test]
    fn assistant_slots_never_expire() {
        let mut b = LeaseBook::<()>::default();
        b.insert(h("a"), slot("assistant:fe", 1), 0, ());
        b.insert(h("a"), slot("browser", 1), 0, ());
        let gone = b.expire(10 * LEASE_TTL_MS);
        assert_eq!(gone.len(), 1);
        assert_eq!(gone[0].0.id, "s2");
        assert_eq!(b.list().len(), 1);
    }

    #[test]
    fn holder_from_origin() {
        let o = Origin { session: Some("kerja".into()), ..Origin::default() };
        assert!(LeaseHolder::from_origin(&o).unwrap_err().contains("pane herdr"));
        let o = Origin { session: Some("kerja".into()), pane_id: Some("w1:p2".into()), ..Origin::default() };
        assert_eq!(LeaseHolder::from_origin(&o).unwrap().to_string(), "kerja/w1:p2");
    }

    #[test]
    fn lease_info_json() {
        let mut b = LeaseBook::<()>::default();
        let i = b.insert(h("p1"), slot("browser", 1), 0, ());
        let s = serde_json::to_string(&i).unwrap();
        assert!(s.contains(r#""kind":"slot","gate":"browser","slot":1"#), "{s}");
        assert!(s.contains(r#""holder":{"session":"kerja","pane":"p1"}"#), "{s}");
    }
}
