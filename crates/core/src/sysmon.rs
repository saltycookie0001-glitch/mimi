//! System monitor: the numbers behind the "System" panel. One thread, one look per second, and only while the
//! panel is open (sysmon_start / sysmon_stop). CPU reuses pcstate's reading; the rest is read here.
//! ponytail: GPU counters are per process, so the GPU query is rebuilt every 10 s (a process that starts in between is
//! missed for up to 10 s). Network sums hardware adapters only (a VPN or virtual switch would count its traffic twice).
//! Upgrade: PdhExpandWildCardPath on every look, and a per-adapter list.
//! ponytail: GPU % sums all 3D engines of all adapters (right for one GPU; two GPUs can add up past 100 and are capped).
//! Upgrade: take the max per GPU adapter LUID. Disk is 100 minus idle time of all disks together.

use crate::events::{Emit, send};
use serde::Serialize;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// The running thread's number; 0 means stopped. A thread ends when this is not its own number any more.
static RUN: AtomicU64 = AtomicU64::new(0);
static NEXT: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Serialize, PartialEq, Debug, Default)]
pub struct Payload {
    cpu: u8,
    ram_used: u64,
    ram_total: u64,
    /// Bytes per second.
    down: u64,
    up: u64,
    /// None when Windows gives no counter: the page hides the row.
    disk: Option<u8>,
    gpu: Option<u8>,
}

/// One adapter's byte counters: (id, received, sent).
type Nic = (u64, u64, u64);

/// Bytes per second between two readings of one counter. A counter that went back (adapter reset) counts as 0.
pub(crate) fn rate(before: u64, now: u64, secs: f64) -> u64 {
    if now < before || secs <= 0.0 {
        return 0;
    }
    ((now - before) as f64 / secs).round() as u64
}

/// (down, up) bytes per second over all adapters that were in both readings.
fn net_rates(before: &[Nic], now: &[Nic], secs: f64) -> (u64, u64) {
    now.iter().fold((0, 0), |(d, u), n| match before.iter().find(|b| b.0 == n.0) {
        Some(b) => (d + rate(b.1, n.1, secs), u + rate(b.2, n.2, secs)),
        None => (d, u), // a new adapter starts counting next look
    })
}

#[cfg(windows)]
mod sys {
    use super::Nic;
    use w62::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2, MIB_IF_TABLE2};
    use w62::Win32::System::Performance::*;
    use w62::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    use w62::core::{PCWSTR, w};

    /// (used, total) physical memory in bytes.
    pub fn ram() -> Option<(u64, u64)> {
        let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        // SAFETY: valid out-structure with its length set.
        unsafe { GlobalMemoryStatusEx(&mut m) }.ok()?;
        Some((m.ullTotalPhys.saturating_sub(m.ullAvailPhys), m.ullTotalPhys))
    }

    /// Byte counters of the adapters that are up, are hardware, and are not loopback or tunnel.
    pub fn nics() -> Vec<Nic> {
        let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
        // SAFETY: Windows fills the pointer; FreeMibTable releases it below.
        if unsafe { GetIfTable2(&mut table) }.is_err() || table.is_null() {
            return Vec::new();
        }
        // SAFETY: the table holds NumEntries rows after the header.
        let rows = unsafe { std::slice::from_raw_parts((*table).Table.as_ptr(), (*table).NumEntries as usize) };
        let out = rows
            .iter()
            .filter(|r| r.OperStatus.0 == 1 && r.Type != 24 && r.Type != 131 && r.InterfaceAndOperStatusFlags._bitfield & 1 == 1)
            .map(|r| (unsafe { r.InterfaceLuid.Value }, r.InOctets, r.OutOctets))
            .collect();
        // SAFETY: allocated by GetIfTable2 above and not used after this.
        unsafe { FreeMibTable(table as *const _) };
        out
    }

    /// One PDH query with one counter (a path with * is read as a sum).
    pub struct Counter {
        query: isize,
        counter: isize,
    }

    impl Counter {
        pub fn new(path: PCWSTR) -> Option<Counter> {
            let (mut q, mut c) = (PDH_HQUERY::default(), PDH_HCOUNTER::default());
            // SAFETY: out-handles are valid; the query is closed in Drop or here on failure.
            unsafe {
                if PdhOpenQueryW(PCWSTR::null(), 0, &mut q) != 0 {
                    return None;
                }
                if PdhAddEnglishCounterW(q, path, 0, &mut c) != 0 || PdhCollectQueryData(q) != 0 {
                    PdhCloseQuery(q);
                    return None;
                }
            }
            Some(Counter { query: q.0 as isize, counter: c.0 as isize })
        }

        /// The summed value since the last look (None on the first look, or when a counter is gone).
        pub fn read(&self) -> Option<f64> {
            let (q, c) = (PDH_HQUERY(self.query as _), PDH_HCOUNTER(self.counter as _));
            // SAFETY: handles from new(); the buffer is sized by the first call.
            unsafe {
                if PdhCollectQueryData(q) != 0 {
                    return None;
                }
                let (mut bytes, mut n) = (0u32, 0u32);
                PdhGetFormattedCounterArrayW(c, PDH_FMT_DOUBLE, &mut bytes, &mut n, None); // PDH_MORE_DATA: sizes only
                if n == 0 {
                    return None;
                }
                let mut buf = vec![0u64; (bytes as usize).div_ceil(8)];
                let items = buf.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
                if PdhGetFormattedCounterArrayW(c, PDH_FMT_DOUBLE, &mut bytes, &mut n, Some(items)) != 0 {
                    return None;
                }
                let items = std::slice::from_raw_parts(items, n as usize);
                let ok: Vec<f64> = items.iter().filter(|i| i.FmtValue.CStatus == 0).map(|i| i.FmtValue.Anonymous.doubleValue).collect();
                (!ok.is_empty()).then(|| ok.iter().sum()) // None when no instance gave a value
            }
        }
    }

    impl Drop for Counter {
        fn drop(&mut self) {
            // SAFETY: closes the query this struct opened (the counter goes with it).
            unsafe { PdhCloseQuery(PDH_HQUERY(self.query as _)) };
        }
    }

    pub fn disk() -> Option<Counter> {
        Counter::new(w!(r"\PhysicalDisk(_Total)\% Idle Time"))
    }
    pub fn gpu() -> Option<Counter> {
        Counter::new(w!(r"\GPU Engine(*engtype_3D)\Utilization Percentage"))
    }
}

#[cfg(not(windows))]
mod sys {
    use super::Nic;
    pub fn ram() -> Option<(u64, u64)> {
        None
    }
    pub fn nics() -> Vec<Nic> {
        Vec::new()
    }
    pub struct Counter;
    impl Counter {
        pub fn read(&self) -> Option<f64> {
            None
        }
    }
    pub fn disk() -> Option<Counter> {
        None
    }
    pub fn gpu() -> Option<Counter> {
        None
    }
}

fn pct(v: Option<f64>) -> Option<u8> {
    v.map(|v| v.round().clamp(0.0, 100.0) as u8)
}

pub fn sysmon_start(emit: &Emit) {
    let emit = emit.clone();
    let me = NEXT.fetch_add(1, Ordering::SeqCst);
    RUN.store(me, Ordering::SeqCst); // an older thread sees a new number and ends
    std::thread::spawn(move || {
        let mut cpu_prev = crate::pcstate::sys::cpu_times();
        let (mut nic_prev, mut at) = (sys::nics(), Instant::now());
        let (disk, mut gpu, mut gpu_age) = (sys::disk(), sys::gpu(), 0u32);
        let mut gpu_last: Option<u8> = None;
        while RUN.load(Ordering::SeqCst) == me {
            std::thread::sleep(Duration::from_secs(1));
            if RUN.load(Ordering::SeqCst) != me {
                break;
            }
            let (cpu_now, nic_now, now) = (crate::pcstate::sys::cpu_times(), sys::nics(), Instant::now());
            let cpu = match (cpu_prev, cpu_now) {
                (Some(a), Some(b)) => crate::pcstate::cpu_percent(a, b).unwrap_or(0),
                _ => 0,
            };
            let (down, up) = net_rates(&nic_prev, &nic_now, now.duration_since(at).as_secs_f64());
            (cpu_prev, nic_prev, at) = (cpu_now, nic_now, now);
            gpu_age += 1;
            if gpu_age >= 10 {
                (gpu, gpu_age) = (sys::gpu(), 0); // new processes get a GPU counter; its first read needs a second look, so keep the last value
            } else {
                gpu_last = pct(gpu.as_ref().and_then(|g| g.read())).or(gpu_last);
            }
            let (ram_used, ram_total) = sys::ram().unwrap_or((0, 0));
            let p = Payload { cpu, ram_used, ram_total, down, up, disk: pct(disk.as_ref().and_then(|d| d.read()).map(|idle| 100.0 - idle)), gpu: gpu_last };
            send(&emit, "sysmon", &p);
        }
    });
}

pub fn sysmon_stop() {
    RUN.store(0, Ordering::SeqCst);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sysmon_event_has_the_apps_shape() {
        let (emit, seen) = crate::events::recorder();
        crate::events::send(&emit, "sysmon", &Payload { cpu: 1, ram_used: 2, ram_total: 3, down: 4, up: 5, disk: None, gpu: Some(6) });
        assert_eq!(seen(), [r#"sysmon {"cpu":1,"ram_used":2,"ram_total":3,"down":4,"up":5,"disk":null,"gpu":6}"#]);
    }

    #[test]
    fn rate_is_bytes_per_second() {
        assert_eq!(rate(1_000, 3_000, 1.0), 2_000);
        assert_eq!(rate(1_000, 2_000, 2.0), 500);
        assert_eq!(rate(0, 1, 0.0), 0, "no time");
    }

    #[test]
    fn a_counter_that_went_back_counts_as_zero() {
        assert_eq!(rate(u64::MAX - 5, 10, 1.0), 0, "wrap");
        assert_eq!(rate(5_000, 100, 1.0), 0, "adapter reset");
    }

    #[test]
    fn net_sums_adapters_present_in_both_readings() {
        let before = [(1, 100, 10), (2, 1_000, 500)];
        let now = [(1, 300, 60), (2, 1_000, 500), (3, 9_999, 9_999)];
        assert_eq!(net_rates(&before, &now, 1.0), (200, 50), "adapter 3 is new: skipped");
        assert_eq!(net_rates(&[(1, 900, 900)], &[(1, 5, 5)], 1.0), (0, 0), "reset");
        assert_eq!(net_rates(&[], &now, 1.0), (0, 0));
    }

    #[test]
    fn percent_is_rounded_and_capped() {
        assert_eq!(pct(Some(33.6)), Some(34));
        assert_eq!(pct(Some(180.0)), Some(100));
        assert_eq!(pct(Some(-1.0)), Some(0));
        assert_eq!(pct(None), None);
    }
}
