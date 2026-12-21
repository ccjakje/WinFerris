use super::*;
use windows_sys::Win32::{
    NetworkManagement::IpHelper::*,
    Networking::WinSock::*,
    System::{IO::DeviceIoControl, Ioctl::*},
};
#[derive(Default)]
pub struct Info {
    pub temp: Option<f64>,
    pub driver: (String, String),
    luid: Option<LUID>,
    pub gpu_limits: Option<(f64, f64)>,
    pub ram: Option<Ram>,
    pub disk: Disk,
    pub net: Network,
    last_net: Option<std::time::Instant>,
}
#[derive(Default)]
pub struct Ram {
    pub installed: u64,
    pub mhz: u16,
    pub slots: u32,
    pub used: u32,
    pub form: &'static str,
}
#[derive(Default)]
pub struct Disk {
    pub name: String,
    pub model: String,
    pub size: u64,
    pub kind: &'static str,
}
#[derive(Default)]
pub struct Network {
    pub name: String,
    pub kind: &'static str,
    pub v4: String,
    pub v6: String,
}
impl Info {
    pub fn refresh(&mut self, f: &metrics::Frame) {
        if self.ram.is_none() {
            self.ram = Some(memory());
        }
        if self.disk.name != f.disk_name {
            self.disk = disk(&f.disk_name);
        }
        if self.last_net.is_none_or(|t| t.elapsed().as_secs() >= 5) {
            self.net = network(&f.adapter);
            self.last_net = Some(std::time::Instant::now());
        }
        if self.gpu_limits.is_none()
            && let Ok(d) = gpu()
        {
            self.gpu_limits = Some((
                d.DedicatedVideoMemory as f64 / 1073741824.,
                d.SharedSystemMemory as f64 / 1073741824.,
            ));
            self.luid = Some(LUID {
                HighPart: d.AdapterLuid.HighPart,
                LowPart: d.AdapterLuid.LowPart,
            });
            self.driver = inventory::driver();
        }
        self.temp = self.luid.and_then(temperature);
    }
}
fn gpu() -> windows::core::Result<windows::Win32::Graphics::Dxgi::DXGI_ADAPTER_DESC1> {
    use windows::Win32::Graphics::Dxgi::*;
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1()?;
        factory.EnumAdapters1(0)?.GetDesc1()
    }
}
fn temperature(luid: LUID) -> Option<f64> {
    use windows_sys::Wdk::Graphics::Direct3D::*;
    unsafe {
        let mut adapter = D3DKMT_OPENADAPTERFROMLUID {
            AdapterLuid: luid,
            hAdapter: 0,
        };
        if D3DKMTOpenAdapterFromLuid(&mut adapter) < 0 {
            return None;
        }
        let mut data = D3DKMT_ADAPTER_PERFDATA::default();
        let mut query = D3DKMT_QUERYADAPTERINFO {
            hAdapter: adapter.hAdapter,
            Type: KMTQAITYPE_ADAPTERPERFDATA,
            pPrivateDriverData: (&raw mut data).cast(),
            PrivateDriverDataSize: size_of::<D3DKMT_ADAPTER_PERFDATA>() as u32,
        };
        let status = D3DKMTQueryAdapterInfo(&mut query);
        D3DKMTCloseAdapter(&D3DKMT_CLOSEADAPTER {
            hAdapter: adapter.hAdapter,
        });
        (status >= 0 && (1..=2000).contains(&data.Temperature))
            .then_some(data.Temperature as f64 / 10.)
    }
}
fn memory() -> Ram {
    let mut m = Ram::default();
    unsafe {
        GetPhysicallyInstalledSystemMemory(&mut m.installed);
        let len = GetSystemFirmwareTable(RSMB, 0, null_mut(), 0);
        if !(8..=16777216).contains(&len) {
            return m;
        }
        let mut data = vec![0; len as usize];
        if GetSystemFirmwareTable(RSMB, 0, data.as_mut_ptr(), len) != len {
            return m;
        }
        let mut bytes = &data[8..];
        while bytes.len() >= 4 {
            let size = bytes[1] as usize;
            if size < 4 || size > bytes.len() || bytes[0] == 127 {
                break;
            }
            if bytes[0] == 17 && size >= 23 {
                m.slots += 1;
                let word = |i: usize| u16::from_le_bytes([bytes[i], bytes[i + 1]]);
                if word(12) != 0 {
                    m.used += 1;
                    m.form = match bytes[14] {
                        9 => "DIMM",
                        13 => "SODIMM",
                        _ => "—",
                    };
                    let speed = if size >= 34 { word(32) } else { 0 };
                    m.mhz = if speed == 0 { word(21) } else { speed };
                }
            }
            let Some(end) = bytes[size..].windows(2).position(|w| w == [0, 0]) else {
                break;
            };
            bytes = &bytes[size + end + 2..];
        }
    }
    m
}
fn disk(name: &str) -> Disk {
    let mut d = Disk {
        name: name.into(),
        kind: "—",
        ..Default::default()
    };
    let Some(id) = name
        .split_whitespace()
        .next()
        .and_then(|n| n.parse::<u32>().ok())
    else {
        return d;
    };
    unsafe {
        let h = CreateFileW(
            wide(&format!(r"\\.\PhysicalDrive{id}")).as_ptr(),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            null(),
            OPEN_EXISTING,
            0,
            null_mut(),
        );
        if h == INVALID_HANDLE_VALUE {
            return d;
        }
        let mut buf = [0u64; 512];
        let mut len = 0;
        if DeviceIoControl(
            h,
            IOCTL_DISK_GET_DRIVE_GEOMETRY_EX,
            null(),
            0,
            buf.as_mut_ptr().cast(),
            4096,
            &mut len,
            null_mut(),
        ) != 0
            && len >= 32
        {
            d.size = buf[3];
        }
        for property in [StorageDeviceProperty, StorageDeviceSeekPenaltyProperty] {
            let q = STORAGE_PROPERTY_QUERY {
                PropertyId: property,
                ..Default::default()
            };
            if DeviceIoControl(
                h,
                IOCTL_STORAGE_QUERY_PROPERTY,
                (&raw const q).cast(),
                size_of::<STORAGE_PROPERTY_QUERY>() as u32,
                buf.as_mut_ptr().cast(),
                4096,
                &mut len,
                null_mut(),
            ) == 0
            {
                continue;
            }
            let bytes =
                std::slice::from_raw_parts(buf.as_ptr().cast::<u8>(), len.min(4096) as usize);
            if property == StorageDeviceProperty
                && bytes.len() >= size_of::<STORAGE_DEVICE_DESCRIPTOR>()
            {
                let desc = &*buf.as_ptr().cast::<STORAGE_DEVICE_DESCRIPTOR>();
                let off = desc.ProductIdOffset as usize;
                if off > 0 && off < bytes.len() {
                    d.model = String::from_utf8_lossy(
                        bytes[off..].split(|b| *b == 0).next().unwrap_or_default(),
                    )
                    .trim()
                    .into();
                }
            } else if property == StorageDeviceSeekPenaltyProperty && bytes.len() > 8 {
                d.kind = if bytes[8] == 0 { "SSD" } else { "HDD" };
            }
        }
        CloseHandle(h);
    }
    d
}
fn network(adapter: &str) -> Network {
    let mut n = Network::default();
    let clean = |s: &str| {
        s.chars()
            .filter(char::is_ascii_alphanumeric)
            .collect::<String>()
            .to_lowercase()
    };
    unsafe {
        let mut len = 65536;
        let mut data = vec![0u64; 8192];
        let mut a = data.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        if GetAdaptersAddresses(0, 0, null(), a, &mut len) != 0 {
            return n;
        }
        while let Some(row) = a.as_ref() {
            a = row.Next;
            if clean(&inventory::from_ptr(row.Description)) != clean(adapter) {
                continue;
            }
            n.name = inventory::from_ptr(row.FriendlyName);
            n.kind = match row.IfType {
                6 => "Ethernet",
                71 => "Wi-Fi",
                _ => "Network",
            };
            let mut u = row.FirstUnicastAddress;
            while let Some(addr) = u.as_ref() {
                u = addr.Next;
                let p = addr.Address.lpSockaddr;
                if p.is_null() {
                    continue;
                }
                match (*p).sa_family {
                    AF_INET => {
                        n.v4 = std::net::Ipv4Addr::from(
                            (*p.cast::<SOCKADDR_IN>())
                                .sin_addr
                                .S_un
                                .S_addr
                                .to_ne_bytes(),
                        )
                        .to_string()
                    }
                    AF_INET6 => {
                        n.v6 =
                            std::net::Ipv6Addr::from((*p.cast::<SOCKADDR_IN6>()).sin6_addr.u.Byte)
                                .to_string()
                    }
                    _ => {}
                }
            }
            break;
        }
    }
    n
}
