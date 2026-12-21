use super::*;
use std::{collections::HashMap, sync::Mutex, time::Instant};
use windows_sys::Win32::System::{
    Diagnostics::{Etw::*, ToolHelp::*},
    Performance::*,
};
#[derive(Default)]
pub struct Frame {
    pub gpu_load: HashMap<String, f64>,
    pub dedicated: Option<f64>,
    pub shared: Option<f64>,
    pub latency: Option<f64>,
    pub speed: Option<f64>,
    pub sent: Option<f64>,
    pub received: Option<f64>,
    pub disk_name: String,
    pub adapter: String,
    pub gpu: Option<f64>,
    pub disk: Option<f64>,
    pub network: Option<f64>,
    pub disk_mb: Option<f64>,
    pub read_mb: Option<f64>,
    pub write_mb: Option<f64>,
    pub mbps: Option<f64>,
    pub engines: HashMap<u32, (f64, String)>,
    pub traffic: Option<HashMap<u32, (f64, f64)>>,
}
fn counter(q: PDH_HQUERY, path: &str) -> PDH_HCOUNTER {
    unsafe {
        let mut h = null_mut();
        PdhAddEnglishCounterW(q, wide(path).as_ptr(), 0, &mut h);
        h
    }
}
fn values(h: PDH_HCOUNTER) -> Option<Vec<(String, f64)>> {
    unsafe {
        if h.is_null() {
            return None;
        }
        let mut bytes = 0;
        let mut n = 0;
        let fmt = PDH_FMT_DOUBLE | 0x8000;
        if PdhGetFormattedCounterArrayW(h, fmt, &mut bytes, &mut n, null_mut()) != PDH_MORE_DATA {
            return None;
        }
        for _ in 0..3 {
            let mut buf = vec![0u64; (bytes as usize).div_ceil(8) + 64];
            bytes = (buf.len() * 8) as u32;
            let ptr = buf.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
            let status = PdhGetFormattedCounterArrayW(h, fmt, &mut bytes, &mut n, ptr);
            if status == PDH_MORE_DATA {
                continue;
            }
            if status != 0 {
                return None;
            }
            let mut result = Vec::new();
            for item in std::slice::from_raw_parts(ptr, n as usize) {
                let v = item.FmtValue.Anonymous.doubleValue;
                if item.FmtValue.CStatus > 1 || !v.is_finite() || item.szName.is_null() {
                    continue;
                }
                let mut len = 0;
                while *item.szName.add(len) != 0 {
                    len += 1
                }
                result.push((
                    String::from_utf16_lossy(std::slice::from_raw_parts(item.szName, len)),
                    v.max(0.),
                ));
            }
            return (!result.is_empty()).then_some(result);
        }
        None
    }
}
impl Frame {
    fn collect_gpu(&mut self, values: Vec<(String, f64)>, adapters: &mut Vec<String>) {
        let mut engines = HashMap::<String, (String, f64)>::new();

        for (name, load) in values {
            let Some((pid, engine)) = name
                .strip_prefix("pid_")
                .and_then(|s| s.split_once("_luid_"))
            else {
                continue;
            };
            let Ok(pid) = pid.parse::<u32>() else {
                continue;
            };
            let Some((key, kind)) = engine.split_once("_engtype_") else {
                continue;
            };
            let adapter = key.split("_eng_").next().unwrap_or(key);
            if !adapters.contains(&adapter.to_owned()) {
                adapters.push(adapter.to_owned());
            }
            let id = adapters
                .iter()
                .position(|v| v == adapter)
                .unwrap_or_default();
            engines
                .entry(key.into())
                .or_insert_with(|| (kind.to_owned(), 0.))
                .1 += load;
            if load > 0.001 && self.engines.get(&pid).is_none_or(|a| load > a.0) {
                self.engines
                    .insert(pid, (load.min(100.), format!("GPU {id} - {kind}")));
            }
        }
        self.gpu = engines
            .values()
            .map(|(_, v)| *v)
            .reduce(f64::max)
            .map(|v| v.min(100.));
        let mut entries: Vec<_> = engines.into_iter().collect();
        entries.sort_by(|a, b| a.0.cmp(&b.0));
        for (key, (kind, value)) in entries {
            if key.starts_with(&adapters[0]) {
                let mut label = kind.clone();
                let mut i = 0;
                while self.gpu_load.contains_key(&label) {
                    i += 1;
                    label = format!("{kind} {i}");
                }
                self.gpu_load.insert(label, value.min(100.));
            }
        }
    }
}
pub struct Sampler {
    adapters: Vec<String>,
    q: PDH_HQUERY,
    handles: [PDH_HCOUNTER; 13],
    trace: Option<Trace>,
    last: Instant,
}
impl Sampler {
    pub fn start() -> Self {
        unsafe {
            let mut q = null_mut();
            PdhOpenQueryW(null(), 0, &mut q);
            let handles = [
                r"\GPU Engine(*)\Utilization Percentage",
                r"\PhysicalDisk(*)\% Idle Time",
                r"\PhysicalDisk(*)\Disk Bytes/sec",
                r"\Network Interface(*)\Bytes Total/sec",
                r"\Network Interface(*)\Current Bandwidth",
                r"\Processor Information(_Total)\% Processor Performance",
                r"\Network Interface(*)\Bytes Sent/sec",
                r"\Network Interface(*)\Bytes Received/sec",
                r"\PhysicalDisk(*)\Disk Read Bytes/sec",
                r"\PhysicalDisk(*)\Disk Write Bytes/sec",
                r"\GPU Adapter Memory(*)\Dedicated Usage",
                r"\GPU Adapter Memory(*)\Shared Usage",
                r"\PhysicalDisk(*)\Avg. Disk sec/Transfer",
            ]
            .map(|p| counter(q, p));
            if !q.is_null() {
                PdhCollectQueryData(q);
            }
            Self {
                adapters: Vec::new(),
                q,
                handles,
                trace: Trace::open(),
                last: Instant::now(),
            }
        }
    }
    pub fn sample(&mut self) -> Frame {
        unsafe {
            let mut f = Frame::default();
            let sec = self.last.elapsed().as_secs_f64().max(0.01);
            self.last = Instant::now();
            if let Some(t) = &self.trace {
                f.traffic = t.take(sec);
            }
            if self.q.is_null() || PdhCollectQueryData(self.q) != 0 {
                return f;
            }
            let [
                gpu,
                idle,
                rate,
                net,
                band,
                speed,
                sent,
                received,
                read,
                write,
                dedicated,
                shared,
                latency,
            ] = self.handles;
            let mut value = PDH_FMT_COUNTERVALUE::default();
            if !speed.is_null()
                && PdhGetFormattedCounterValue(
                    speed,
                    PDH_FMT_DOUBLE | 0x8000,
                    null_mut(),
                    &mut value,
                ) == 0
                && value.CStatus <= 1
            {
                f.speed = inventory::mhz()
                    .map(|base| base as f64 * value.Anonymous.doubleValue / 100000.);
            }
            let sum = |c| values(c).map(|v| v.iter().map(|(_, x)| x * 8. / 1e6).sum::<f64>());
            f.sent = sum(sent);
            f.received = sum(received);
            if let Some(v) = values(gpu) {
                f.collect_gpu(v, &mut self.adapters);
            }
            if let Some(v) = values(idle) {
                f.disk_name = v
                    .iter()
                    .filter(|(k, _)| k != "_Total")
                    .min_by(|a, b| a.1.total_cmp(&b.1))
                    .map(|(n, _)| n.clone())
                    .unwrap_or_default();
                f.disk = v
                    .iter()
                    .filter(|(k, _)| k != "_Total")
                    .map(|(_, x)| (100. - x).clamp(0., 100.))
                    .reduce(f64::max);
            }
            let memory = |counter| {
                values(counter)?
                    .into_iter()
                    .find(|(k, _)| {
                        self.adapters
                            .first()
                            .is_some_and(|id| k.trim_start_matches("luid_") == id)
                    })
                    .map(|(_, v)| v / 1073741824.)
            };
            f.dedicated = memory(dedicated);
            f.shared = memory(shared);
            f.latency = values(latency)
                .and_then(|v| v.into_iter().find(|(k, _)| k == &f.disk_name))
                .map(|(_, v)| v * 1000.);
            let throughput = |counter| {
                values(counter)?
                    .into_iter()
                    .find(|(k, _)| k == &f.disk_name)
                    .map(|(_, x)| x / 1e6)
            };
            f.disk_mb = throughput(rate);
            f.read_mb = throughput(read);
            f.write_mb = throughput(write);
            if let Some(v) = values(net) {
                f.adapter = v
                    .iter()
                    .max_by(|a, b| a.1.total_cmp(&b.1))
                    .map(|(k, _)| k.clone())
                    .unwrap_or_default();
                let bw: HashMap<_, _> = values(band).unwrap_or_default().into_iter().collect();
                f.network = v
                    .iter()
                    .filter_map(|(name, x)| {
                        bw.get(name)
                            .filter(|b| **b > 0.)
                            .map(|b| (x * 800. / b).min(100.))
                    })
                    .reduce(f64::max);
                f.mbps = Some(v.iter().map(|(_, x)| x * 8. / 1e6).sum());
            }
            f
        }
    }
}
impl Drop for Sampler {
    fn drop(&mut self) {
        unsafe {
            if !self.q.is_null() {
                PdhCloseQuery(self.q);
            }
        }
    }
}

// Real-time counters only. No packet data, file names or addresses are retained.
#[derive(Default)]
struct Bytes {
    disk_by_tid: HashMap<u32, u64>,
    net_by_pid: HashMap<u32, u64>,
}
unsafe extern "system" fn record(event: *mut EVENT_RECORD) {
    unsafe {
        let e = &*event;
        let head = &e.EventHeader;
        if e.UserData.is_null() || e.UserContext.is_null() || e.UserDataLength < 8 {
            return;
        }
        let op = head.EventDescriptor.Opcode;
        let ctx = &*e.UserContext.cast::<Mutex<Bytes>>();
        let word = |offset: usize| {
            e.UserData
                .cast::<u8>()
                .add(offset)
                .cast::<u32>()
                .read_unaligned()
        };
        let provider = head.ProviderId.data1;
        if (provider == TcpIpGuid.data1 || provider == UdpIpGuid.data1)
            && matches!(op, 10 | 11 | 26 | 27)
        {
            if let Ok(mut b) = ctx.lock() {
                *b.net_by_pid.entry(word(0)).or_default() += word(4) as u64;
            }
        } else if provider == DiskIoGuid.data1
            && matches!(op, 10 | 11)
            && e.UserDataLength >= 52
            && let Ok(mut b) = ctx.lock()
        {
            *b.disk_by_tid.entry(word(48)).or_default() += word(8) as u64;
        }
    }
}
#[repr(C)]
struct Properties {
    header: EVENT_TRACE_PROPERTIES,
    space: [u16; 1024],
}
struct Trace {
    session: CONTROLTRACE_HANDLE,
    reader: PROCESSTRACE_HANDLE,
    worker: Option<std::thread::JoinHandle<()>>,
    bytes: Box<Mutex<Bytes>>,
    props: Box<Properties>,
}
impl Trace {
    fn open() -> Option<Self> {
        unsafe {
            let mut props: Box<Properties> = Box::new(std::mem::zeroed());
            let p = &mut props.header;
            p.Wnode.BufferSize = size_of::<Properties>() as u32;
            p.Wnode.Flags = WNODE_FLAG_TRACED_GUID;
            p.Wnode.ClientContext = 1;
            p.Wnode.Guid = new_guid()?;
            p.LogFileMode = EVENT_TRACE_REAL_TIME_MODE | EVENT_TRACE_SYSTEM_LOGGER_MODE;
            p.EnableFlags = EVENT_TRACE_FLAG_DISK_IO
                | EVENT_TRACE_FLAG_DISK_IO_INIT
                | EVENT_TRACE_FLAG_NETWORK_TCPIP;
            p.FlushTimer = 1;
            p.LoggerNameOffset = size_of::<EVENT_TRACE_PROPERTIES>() as u32;
            let mut name = wide(&format!("WinFerris-Metrics-{}", std::process::id()));
            let mut session = CONTROLTRACE_HANDLE::default();
            if StartTraceW(&mut session, name.as_ptr(), p) != 0 {
                return None;
            }
            let mut bytes = Box::<Mutex<Bytes>>::default();
            let mut log = EVENT_TRACE_LOGFILEW {
                LoggerName: name.as_mut_ptr(),
                Context: (&raw mut *bytes).cast(),
                ..Default::default()
            };
            log.Anonymous1.ProcessTraceMode =
                PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD;
            log.Anonymous2.EventRecordCallback = Some(record);
            let reader = OpenTraceW(&mut log);
            let mut trace = Self {
                session,
                reader,
                worker: None,
                bytes,
                props,
            };
            if reader.Value == u64::MAX {
                return None;
            }
            trace.worker = Some(
                std::thread::Builder::new()
                    .name("WinFerris metrics".into())
                    .spawn(move || {
                        ProcessTrace(&reader, 1, null(), null());
                    })
                    .ok()?,
            );
            Some(trace)
        }
    }
    fn take(&self, seconds: f64) -> Option<HashMap<u32, (f64, f64)>> {
        unsafe {
            if self.worker.as_ref()?.is_finished() {
                return None;
            }
            let b = std::mem::take(&mut *self.bytes.lock().ok()?);
            let mut map = HashMap::new();
            for (pid, n) in b.net_by_pid {
                map.insert(pid, (0., n as f64 * 8. / seconds / 1e6));
            }
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
            if snap == INVALID_HANDLE_VALUE {
                return None;
            }
            let mut t = THREADENTRY32 {
                dwSize: size_of::<THREADENTRY32>() as u32,
                ..Default::default()
            };
            let mut ok = Thread32First(snap, &mut t);
            while ok != 0 {
                if let Some(n) = b.disk_by_tid.get(&t.th32ThreadID) {
                    map.entry(t.th32OwnerProcessID).or_default().0 += *n as f64 / seconds / 1e6;
                }
                ok = Thread32Next(snap, &mut t);
            }
            CloseHandle(snap);
            Some(map)
        }
    }
}
fn new_guid() -> Option<windows_sys::core::GUID> {
    unsafe {
        let mut id = std::mem::zeroed();
        (CoCreateGuid(&mut id) >= 0).then_some(id)
    }
}
impl Drop for Trace {
    fn drop(&mut self) {
        unsafe {
            ControlTraceW(
                self.session,
                null(),
                &mut self.props.header,
                EVENT_TRACE_CONTROL_STOP,
            );
            if self.reader.Value != u64::MAX {
                CloseTrace(self.reader);
            }
            if let Some(t) = self.worker.take() {
                let _ = t.join();
            }
        }
    }
}
// The optional UAC helper can publish only numeric PID/rate samples.
// An unpredictable per-launch mapping carries no commands or paths.
use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
const WORDS: usize = 4 + 3 * 4096;
pub struct Channel {
    mapping: HANDLE,
    view: MEMORY_MAPPED_VIEW_ADDRESS,
    owner: bool,
}
impl Channel {
    fn connect(token: &str, owner: bool) -> Option<Self> {
        unsafe {
            if token.len() != 32 || !token.bytes().all(|b| b.is_ascii_hexdigit()) {
                return None;
            }
            let name = wide(&format!(r"Local\WinFerrisMetrics-{token}"));
            let len = WORDS * 4;
            let mapping = if owner {
                CreateFileMappingW(
                    INVALID_HANDLE_VALUE,
                    null(),
                    PAGE_READWRITE,
                    0,
                    len as u32,
                    name.as_ptr(),
                )
            } else {
                OpenFileMappingW(FILE_MAP_WRITE, 0, name.as_ptr())
            };
            if mapping.is_null() {
                return None;
            }
            if owner && GetLastError() == ERROR_ALREADY_EXISTS {
                CloseHandle(mapping);
                return None;
            }
            let view = MapViewOfFile(mapping, FILE_MAP_WRITE, 0, 0, len);
            if view.Value.is_null() {
                CloseHandle(mapping);
                return None;
            }
            let this = Self {
                mapping,
                view,
                owner,
            };
            if owner {
                this.data()[0].store(1, SeqCst);
            }
            Some(this)
        }
    }
    fn data(&self) -> &[AtomicU32] {
        unsafe { std::slice::from_raw_parts(self.view.Value.cast(), WORDS) }
    }
    pub fn launch(h: HWND) -> Option<Self> {
        unsafe {
            let guid = new_guid()?;
            let token = format!(
                "{:032x}",
                u128::from_ne_bytes(std::mem::transmute::<windows_sys::core::GUID, [u8; 16]>(
                    guid
                ))
            );
            let ch = Self::connect(&token, true)?;
            let path = std::env::current_exe().ok()?;
            if ShellExecuteW(
                h,
                wide("runas").as_ptr(),
                wide(path.to_str()?).as_ptr(),
                wide(&format!("--io-monitor={token}")).as_ptr(),
                null(),
                SW_HIDE,
            ) as usize
                <= 32
            {
                return None;
            }
            Some(ch)
        }
    }
    fn publish(&self, map: &HashMap<u32, (f64, f64)>) {
        let d = self.data();
        d[1].fetch_add(1, SeqCst);
        for (words, (&pid, &(disk, net))) in d[4..].as_chunks::<3>().0.iter().zip(map) {
            words[0].store(pid, SeqCst);
            words[1].store((disk as f32).to_bits(), SeqCst);
            words[2].store((net as f32).to_bits(), SeqCst);
        }
        d[2].store(map.len().min(4096) as u32, SeqCst);
        d[1].fetch_add(1, SeqCst);
    }
    pub fn read(&self) -> Option<HashMap<u32, (f64, f64)>> {
        let d = self.data();
        d[3].fetch_add(1, SeqCst);
        let seq = d[1].load(SeqCst);
        if seq == 0 || seq & 1 != 0 || d[0].load(SeqCst) != 1 {
            return None;
        }
        let mut map = HashMap::new();
        for words in d[4..]
            .as_chunks::<3>()
            .0
            .iter()
            .take(d[2].load(SeqCst) as usize)
        {
            map.insert(
                words[0].load(SeqCst),
                (
                    f32::from_bits(words[1].load(SeqCst)) as f64,
                    f32::from_bits(words[2].load(SeqCst)) as f64,
                ),
            );
        }
        (d[1].load(SeqCst) == seq).then_some(map)
    }
    pub fn failed(&self) -> bool {
        self.data()[0].load(SeqCst) == 2
    }
}
impl Drop for Channel {
    fn drop(&mut self) {
        unsafe {
            self.data()[0].store(if self.owner { 0 } else { 2 }, SeqCst);
            UnmapViewOfFile(self.view);
            CloseHandle(self.mapping);
        }
    }
}
pub fn monitor(token: &str) {
    let Some(ch) = Channel::connect(token, false) else {
        return;
    };
    let Some(t) = Trace::open() else { return };
    let mut last = Instant::now();
    let mut alive = last;
    let mut seq = 0;
    while ch.data()[0].load(SeqCst) == 1 && alive.elapsed().as_secs() < 30 {
        std::thread::sleep(std::time::Duration::from_secs(1));
        let next = ch.data()[3].load(SeqCst);
        if next != seq {
            seq = next;
            alive = Instant::now()
        }
        let Some(map) = t.take(last.elapsed().as_secs_f64()) else {
            break;
        };
        last = Instant::now();
        ch.publish(&map);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn busiest_engine() {
        let mut f = Frame::default();
        f.collect_gpu(
            vec![
                ("pid_1_luid_a_phys_0_eng_0_engtype_3D".into(), 24.),
                ("pid_2_luid_a_phys_0_eng_0_engtype_3D".into(), 33.),
                ("pid_2_luid_a_phys_0_eng_1_engtype_Copy".into(), 14.),
            ],
            &mut vec![],
        );
        assert_eq!(f.gpu, Some(57.));
        assert_eq!(f.engines[&2].0, 33.);
    }
    #[test]
    fn live() {
        let mut s = Sampler::start();
        std::thread::sleep(std::time::Duration::from_millis(1200));
        let f = s.sample();
        println!(
            "GPU {:?} memory {:?}/{:?} latency {:?}",
            f.gpu_load, f.dedicated, f.shared, f.latency
        );
        println!(
            "GPU {:?} disk {:?} throughput {:?} network {:?} Mbps {:?} per-PID ETW {} Read {:?} Write {:?}",
            f.gpu,
            f.disk,
            f.disk_mb,
            f.network,
            f.mbps,
            f.traffic.is_some(),
            f.read_mb,
            f.write_mb
        );
    }

    #[test]
    fn publish_and_shutdown() {
        let id = new_guid().unwrap();
        let token = format!("{:032x}", unsafe {
            std::mem::transmute::<windows_sys::core::GUID, u128>(id)
        });
        let owner = Channel::connect(&token, true).unwrap();
        let helper = Channel::connect(&token, false).unwrap();
        helper.publish(&HashMap::from([(123, (3.5, 4.75))]));
        assert_eq!(owner.read().unwrap()[&123], (3.5, 4.75));
        drop(owner);
        assert_eq!(helper.data()[0].load(SeqCst), 0);
    }
    #[test]
    fn decode_events() {
        let ctx = Mutex::new(Bytes::default());
        let mut payload = [0u32; 13];
        payload[0] = 42;
        payload[1] = 100;
        payload[2] = 512;
        payload[12] = 333;
        let mut event = EVENT_RECORD {
            UserContext: (&raw const ctx).cast_mut().cast(),
            UserData: payload.as_mut_ptr().cast(),
            UserDataLength: 52,
            ..Default::default()
        };
        event.EventHeader.ProviderId = TcpIpGuid;
        event.EventHeader.EventDescriptor.Opcode = 10;
        unsafe {
            record(&mut event);
            event.EventHeader.ProviderId = UdpIpGuid;
            record(&mut event);
            event.EventHeader.ProviderId = DiskIoGuid;
            record(&mut event);
        }
        let b = ctx.into_inner().unwrap();
        assert_eq!(b.net_by_pid[&42], 200);
        assert_eq!(b.disk_by_tid[&333], 512);
    }
}
