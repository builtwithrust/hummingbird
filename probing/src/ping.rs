//! Cross-platform ICMP echo — no `ping.exe`.
//!
//! - Windows: IP Helper (`IcmpSendEcho` / `Icmp6SendEcho2`), same family as .NET `Ping`
//! - Other OS: `surge-ping` raw ICMP sockets
//!
//! RTT on Windows is measured with a high-resolution clock. The API's
//! `RoundTripTime` field often returns `0` for fast replies (coarse tick timer).

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use anyhow::{anyhow, Context, Result};
use parking_lot::RwLock;

#[derive(Debug, Clone)]
pub struct PingResult {
    pub success: bool,
    pub round_trip_ms: Option<f64>,
}

const DNS_TTL: Duration = Duration::from_secs(300);
/// Cap hostname entries so renames / churn cannot grow the map without bound.
const DNS_CACHE_MAX: usize = 512;

struct DnsCache {
    map: RwLock<HashMap<String, (IpAddr, Instant)>>,
}

impl DnsCache {
    fn global() -> &'static DnsCache {
        static CACHE: OnceLock<DnsCache> = OnceLock::new();
        CACHE.get_or_init(|| DnsCache {
            map: RwLock::new(HashMap::new()),
        })
    }

    fn get(&self, key: &str) -> Option<IpAddr> {
        let mut g = self.map.write();
        match g.get(key).copied() {
            Some((ip, at)) if at.elapsed() <= DNS_TTL => Some(ip),
            Some(_) => {
                g.remove(key);
                None
            }
            None => None,
        }
    }

    fn put(&self, key: String, ip: IpAddr) {
        let mut g = self.map.write();
        Self::purge_expired(&mut g);
        if g.len() >= DNS_CACHE_MAX && !g.contains_key(&key) {
            // Drop oldest entry to keep a hard ceiling.
            if let Some(oldest) = g
                .iter()
                .min_by_key(|(_, (_, at))| *at)
                .map(|(k, _)| k.clone())
            {
                g.remove(&oldest);
            }
        }
        g.insert(key, (ip, Instant::now()));
    }

    fn invalidate(&self, key: &str) {
        self.map.write().remove(key);
    }

    fn purge_expired(map: &mut HashMap<String, (IpAddr, Instant)>) {
        map.retain(|_, (_, at)| at.elapsed() <= DNS_TTL);
    }
}

/// Drop a cached hostname resolution (call after host address edits).
pub fn invalidate_dns_cache(address: &str) {
    let key = address.trim().to_ascii_lowercase();
    if key.parse::<IpAddr>().is_err() {
        DnsCache::global().invalidate(&key);
    }
}

pub async fn ping_host(address: &str, timeout: Duration) -> Result<PingResult> {
    let addr = resolve_address(address).await?;

    #[cfg(windows)]
    {
        tokio::task::spawn_blocking(move || windows_icmp::ping(addr, timeout))
            .await
            .context("ping task join")?
    }

    #[cfg(not(windows))]
    {
        unix_icmp::ping(addr, timeout).await
    }
}

fn normalize_ip(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V6(v6) => v6
            .to_ipv4_mapped()
            .map(IpAddr::V4)
            .unwrap_or(IpAddr::V6(v6)),
        other => other,
    }
}

async fn resolve_address(address: &str) -> Result<IpAddr> {
    let trimmed = address.trim();
    if let Ok(ip) = trimmed.parse::<IpAddr>() {
        return Ok(normalize_ip(ip));
    }

    let key = trimmed.to_ascii_lowercase();
    if let Some(ip) = DnsCache::global().get(&key) {
        return Ok(ip);
    }

    let lookup = tokio::net::lookup_host((trimmed, 0))
        .await
        .with_context(|| format!("resolve {trimmed}"))?;

    let mut addrs: Vec<IpAddr> = lookup.map(|s| normalize_ip(s.ip())).collect();
    addrs.sort_by_key(|ip| match ip {
        IpAddr::V4(_) => 0u8,
        IpAddr::V6(_) => 1u8,
    });
    let ip = addrs
        .into_iter()
        .next()
        .ok_or_else(|| anyhow!("no addresses for {trimmed}"))?;
    DnsCache::global().put(key, ip);
    Ok(ip)
}

#[cfg(windows)]
mod windows_icmp {
    use std::mem::size_of;
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
    use std::sync::OnceLock;
    use std::time::{Duration, Instant};

    use anyhow::Result;
    use parking_lot::Mutex;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::NetworkManagement::IpHelper::{
        Icmp6CreateFile, Icmp6SendEcho2, IcmpCloseHandle, IcmpCreateFile, IcmpSendEcho,
        ICMPV6_ECHO_REPLY_LH, ICMP_ECHO_REPLY,
    };
    use windows::Win32::Networking::WinSock::{AF_INET6, IN6_ADDR, SOCKADDR_IN6};

    use super::PingResult;

    struct IcmpHandle(HANDLE);

    // SAFETY: IP Helper ICMP handles are usable from any thread; we serialize via Mutex.
    unsafe impl Send for IcmpHandle {}
    unsafe impl Sync for IcmpHandle {}

    impl Drop for IcmpHandle {
        fn drop(&mut self) {
            unsafe {
                let _ = IcmpCloseHandle(self.0);
            }
        }
    }

    /// Concurrent probes share a pool of ICMP handles (CreateFile once per slot).
    const ICMP_POOL_SIZE: usize = 32;

    fn pool_v4() -> Result<&'static [Mutex<IcmpHandle>]> {
        static POOL: OnceLock<Vec<Mutex<IcmpHandle>>> = OnceLock::new();
        if let Some(p) = POOL.get() {
            return Ok(p.as_slice());
        }
        let mut handles = Vec::with_capacity(ICMP_POOL_SIZE);
        for _ in 0..ICMP_POOL_SIZE {
            let raw = unsafe { IcmpCreateFile()? };
            handles.push(Mutex::new(IcmpHandle(raw)));
        }
        let _ = POOL.set(handles);
        Ok(POOL.get().expect("icmp v4 pool").as_slice())
    }

    fn pool_v6() -> Result<&'static [Mutex<IcmpHandle>]> {
        static POOL: OnceLock<Vec<Mutex<IcmpHandle>>> = OnceLock::new();
        if let Some(p) = POOL.get() {
            return Ok(p.as_slice());
        }
        let mut handles = Vec::with_capacity(ICMP_POOL_SIZE);
        for _ in 0..ICMP_POOL_SIZE {
            let raw = unsafe { Icmp6CreateFile()? };
            handles.push(Mutex::new(IcmpHandle(raw)));
        }
        let _ = POOL.set(handles);
        Ok(POOL.get().expect("icmp v6 pool").as_slice())
    }

    fn acquire<'a>(pool: &'a [Mutex<IcmpHandle>]) -> parking_lot::MutexGuard<'a, IcmpHandle> {
        for slot in pool {
            if let Some(g) = slot.try_lock() {
                return g;
            }
        }
        pool[0].lock()
    }

    pub fn ping(addr: IpAddr, timeout: Duration) -> Result<PingResult> {
        match addr {
            IpAddr::V4(v4) => icmp_v4(v4, timeout),
            IpAddr::V6(v6) => icmp_v6(v6, timeout),
        }
    }

    fn icmp_v4(v4: Ipv4Addr, timeout: Duration) -> Result<PingResult> {
        let pool = pool_v4()?;
        let guard = acquire(pool);
        unsafe {
            let dest = u32::from_ne_bytes(v4.octets());
            let request = [0u8; 32];
            let mut reply_buf = reply_buffer(size_of::<ICMP_ECHO_REPLY>() + request.len());
            let timeout_ms = timeout_ms(timeout);

            let started = Instant::now();
            let n = IcmpSendEcho(
                guard.0,
                dest,
                request.as_ptr().cast(),
                request.len() as u16,
                None,
                reply_buf.as_mut_ptr().cast(),
                (reply_buf.len() * 8) as u32,
                timeout_ms,
            );
            let elapsed_ms = elapsed_ms(started);

            if n == 0 {
                return Ok(fail());
            }

            let reply = &*(reply_buf.as_ptr() as *const ICMP_ECHO_REPLY);
            if reply.Status != 0 {
                return Ok(fail());
            }

            Ok(PingResult {
                success: true,
                round_trip_ms: Some(pick_rtt(reply.RoundTripTime, elapsed_ms)),
            })
        }
    }

    fn icmp_v6(v6: Ipv6Addr, timeout: Duration) -> Result<PingResult> {
        let pool = pool_v6()?;
        let guard = acquire(pool);
        unsafe {
            let request = [0u8; 32];
            let mut reply_buf = reply_buffer(size_of::<ICMPV6_ECHO_REPLY_LH>() + request.len());
            let timeout_ms = timeout_ms(timeout);

            let source = SOCKADDR_IN6 {
                sin6_family: AF_INET6,
                ..Default::default()
            };
            let mut dest = SOCKADDR_IN6 {
                sin6_family: AF_INET6,
                ..Default::default()
            };
            dest.sin6_addr = IN6_ADDR {
                u: windows::Win32::Networking::WinSock::IN6_ADDR_0 { Byte: v6.octets() },
            };

            let started = Instant::now();
            let n = Icmp6SendEcho2(
                guard.0,
                None,
                None,
                None,
                &source,
                &dest,
                request.as_ptr().cast(),
                request.len() as u16,
                None,
                reply_buf.as_mut_ptr().cast(),
                (reply_buf.len() * 8) as u32,
                timeout_ms,
            );
            let elapsed_ms = elapsed_ms(started);

            if n == 0 {
                return Ok(fail());
            }

            let reply = &*(reply_buf.as_ptr() as *const ICMPV6_ECHO_REPLY_LH);
            if reply.Status != 0 {
                return Ok(fail());
            }

            Ok(PingResult {
                success: true,
                round_trip_ms: Some(pick_rtt(reply.RoundTripTime, elapsed_ms)),
            })
        }
    }

    /// 8-byte-aligned reply buffer (so casting to the reply struct is sound) with room for the
    /// documented extras: 8 bytes of ICMP error data plus an IO_STATUS_BLOCK.
    fn reply_buffer(base_bytes: usize) -> Vec<u64> {
        vec![0u64; (base_bytes + 64).div_ceil(8)]
    }

    fn pick_rtt(api_ms: u32, elapsed_ms: f64) -> f64 {
        let api = api_ms as f64;
        if api > 0.0 {
            if elapsed_ms > 0.0 && (elapsed_ms - api).abs() <= 2.0 {
                elapsed_ms
            } else {
                api
            }
        } else {
            elapsed_ms.max(0.01)
        }
    }

    fn elapsed_ms(started: Instant) -> f64 {
        started.elapsed().as_secs_f64() * 1000.0
    }

    fn timeout_ms(timeout: Duration) -> u32 {
        timeout.as_millis().clamp(1, u32::MAX as u128) as u32
    }

    fn fail() -> PingResult {
        PingResult {
            success: false,
            round_trip_ms: None,
        }
    }
}

#[cfg(not(windows))]
mod unix_icmp {
    use std::net::IpAddr;
    use std::sync::OnceLock;
    use std::time::Duration;

    use anyhow::{Context, Result};
    use rand::Rng;
    use surge_ping::{Client, Config, PingIdentifier, PingSequence, ICMP};

    use super::PingResult;

    pub async fn ping(addr: IpAddr, timeout: Duration) -> Result<PingResult> {
        let client = shared_client(addr)?;
        let ident = PingIdentifier(rand::thread_rng().gen());
        let mut pinger = client.pinger(addr, ident).await;
        pinger.timeout(timeout);

        match pinger.ping(PingSequence(0), &[]).await {
            Ok((_, rtt)) => Ok(PingResult {
                success: true,
                round_trip_ms: Some((rtt.as_secs_f64() * 1000.0).max(0.01)),
            }),
            Err(_) => Ok(PingResult {
                success: false,
                round_trip_ms: None,
            }),
        }
    }

    fn shared_client(addr: IpAddr) -> Result<&'static Client> {
        static CLIENT_V4: OnceLock<Client> = OnceLock::new();
        static CLIENT_V6: OnceLock<Client> = OnceLock::new();

        match addr {
            IpAddr::V4(_) => {
                if let Some(c) = CLIENT_V4.get() {
                    return Ok(c);
                }
                let client = Client::new(&Config::builder().kind(ICMP::V4).build())
                    .context("create ICMPv4 client")?;
                Ok(CLIENT_V4.get_or_init(|| client))
            }
            IpAddr::V6(_) => {
                if let Some(c) = CLIENT_V6.get() {
                    return Ok(c);
                }
                let client = Client::new(&Config::builder().kind(ICMP::V6).build())
                    .context("create ICMPv6 client")?;
                Ok(CLIENT_V6.get_or_init(|| client))
            }
        }
    }
}
