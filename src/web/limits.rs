//! Caps on open connections, so one client cannot use up the server's
//! memory or file handles by opening connections and leaving them open.
//!
//! - At most `max_total` connections at once.
//! - At most `max_per_client` from one client: one IPv4 address, or one
//!   IPv6 /64 network (one household or server usually gets a whole /64).
//!   Loopback is exempt, since a reverse proxy on this machine connects
//!   from there for every client.
//!
//! A connection over a cap is closed at once. Timeouts for slow clients are
//! set in `web::run`.

use std::{
    collections::HashMap,
    net::{IpAddr, Ipv6Addr},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

/// How often a refused connection is logged, at most.
const WARNING_INTERVAL: Duration = Duration::from_secs(10);

#[derive(Clone)]
pub struct ConnectionLimits {
    inner: Arc<Inner>,
}

struct Inner {
    max_total: usize,
    max_per_client: usize,
    counts: Mutex<Counts>,
}

#[derive(Default)]
struct Counts {
    total: usize,
    per_client: HashMap<IpAddr, usize>,
    last_warning: Option<Instant>,
    refused_since_warning: u64,
}

/// Holds a connection's place until dropped.
pub struct ConnectionPermit {
    inner: Arc<Inner>,
    /// `None` for loopback, which has no per-client count.
    client: Option<IpAddr>,
}

impl ConnectionLimits {
    pub fn new(max_total: usize, max_per_client: usize) -> Self {
        Self {
            inner: Arc::new(Inner {
                max_total,
                max_per_client,
                counts: Mutex::new(Counts::default()),
            }),
        }
    }

    /// A permit for a new connection from `peer`, or `None` if a cap is
    /// reached (the refusal is logged now and then).
    pub fn try_acquire(&self, peer: IpAddr) -> Option<ConnectionPermit> {
        let peer = peer.to_canonical();
        let client = (!peer.is_loopback()).then(|| client_key(peer));
        let mut counts = self.inner.lock();

        let client_count = client.map_or(0, |client| {
            counts.per_client.get(&client).copied().unwrap_or(0)
        });
        let refused = if counts.total >= self.inner.max_total {
            Some("the server has too many open connections")
        } else if client_count >= self.inner.max_per_client {
            Some("one client has too many open connections")
        } else {
            None
        };
        if let Some(reason) = refused {
            counts.refused_since_warning += 1;
            let now = Instant::now();
            if counts
                .last_warning
                .is_none_or(|last| now.duration_since(last) >= WARNING_INTERVAL)
            {
                eprintln!(
                    "Refused {} HTTP connection(s): {reason} (latest from {peer})",
                    counts.refused_since_warning
                );
                counts.last_warning = Some(now);
                counts.refused_since_warning = 0;
            }
            return None;
        }

        counts.total += 1;
        if let Some(client) = client {
            *counts.per_client.entry(client).or_insert(0) += 1;
        }
        drop(counts);
        Some(ConnectionPermit {
            inner: Arc::clone(&self.inner),
            client,
        })
    }

    #[cfg(test)]
    fn open(&self) -> usize {
        self.inner.lock().total
    }
}

impl Inner {
    fn lock(&self) -> MutexGuard<'_, Counts> {
        // The counts stay usable even if a panic interrupted an update.
        self.counts.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Drop for ConnectionPermit {
    fn drop(&mut self) {
        let mut counts = self.inner.lock();
        counts.total = counts.total.saturating_sub(1);
        if let Some(client) = self.client {
            if let Some(count) = counts.per_client.get_mut(&client) {
                *count -= 1;
                if *count == 0 {
                    counts.per_client.remove(&client);
                }
            }
        }
    }
}

/// The address itself for IPv4, its /64 network for IPv6.
fn client_key(peer: IpAddr) -> IpAddr {
    match peer {
        IpAddr::V4(_) => peer,
        IpAddr::V6(address) => {
            let network = u128::from(address) & !((1u128 << 64) - 1);
            IpAddr::V6(Ipv6Addr::from(network))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(text: &str) -> IpAddr {
        text.parse().unwrap()
    }

    #[test]
    fn caps_each_client_and_the_total() {
        let limits = ConnectionLimits::new(4, 2);
        let a1 = limits.try_acquire(ip("203.0.113.1")).unwrap();
        let _a2 = limits.try_acquire(ip("203.0.113.1")).unwrap();
        assert!(limits.try_acquire(ip("203.0.113.1")).is_none());

        // Same IPv6 /64, different address: same client.
        let _b1 = limits.try_acquire(ip("2001:db8:0:1::1")).unwrap();
        let _b2 = limits.try_acquire(ip("2001:db8:0:1::2")).unwrap();
        assert!(
            limits.try_acquire(ip("2001:db8:0:2::1")).is_none(),
            "total cap"
        );

        drop(a1);
        assert_eq!(limits.open(), 3);
        assert!(limits.try_acquire(ip("203.0.113.1")).is_some());
    }

    #[test]
    fn loopback_has_no_per_client_cap() {
        let limits = ConnectionLimits::new(3, 1);
        let permits: Vec<_> = (0..3)
            .map(|_| limits.try_acquire(ip("127.0.0.1")).unwrap())
            .collect();
        assert!(
            limits.try_acquire(ip("::1")).is_none(),
            "total cap still applies"
        );
        drop(permits);
        assert_eq!(limits.open(), 0);
    }
}
