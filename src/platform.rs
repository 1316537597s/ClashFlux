use crate::model::{Flow, Owners};
pub struct Adapter {
    pub name: String,
    pub hardware: bool,
    pub route: bool,
    pub value: Flow,
    #[cfg(windows)]
    pub index: u32,
}

#[cfg(windows)]
mod win {
    use super::*;
    use std::ptr::null_mut;
    use windows_sys::Win32::{
        Foundation::{CloseHandle, INVALID_HANDLE_VALUE, LocalFree},
        NetworkManagement::IpHelper::*,
        Security::Cryptography::*,
        System::Diagnostics::ToolHelp::*,
    };
    pub fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }
    fn decode(v: &[u16]) -> String {
        String::from_utf16_lossy(&v[..v.iter().position(|x| *x == 0).unwrap_or(v.len())])
    }
    pub fn adapters() -> Vec<Adapter> {
        let mut result = Vec::new();
        // GetIfTable2 owns the variable length array until FreeMibTable.
        unsafe {
            let mut routes = null_mut();
            let mut gateways = std::collections::HashSet::new();
            if GetIpForwardTable2(0, &mut routes) == 0 {
                for route in std::slice::from_raw_parts(
                    std::ptr::addr_of!((*routes).Table).cast::<MIB_IPFORWARD_ROW2>(),
                    (*routes).NumEntries as usize,
                ) {
                    if route.DestinationPrefix.PrefixLength == 0 && !route.Loopback {
                        gateways.insert(route.InterfaceIndex);
                    }
                }
                FreeMibTable(routes.cast());
            }
            let mut ptr = null_mut();
            if GetIfTable2(&mut ptr) != 0 {
                return result;
            }
            for row in std::slice::from_raw_parts(
                std::ptr::addr_of!((*ptr).Table).cast::<MIB_IF_ROW2>(),
                (*ptr).NumEntries as usize,
            ) {
                if row.Type == 24 || row.OperStatus != 1 {
                    continue;
                }
                result.push(Adapter {
                    index: row.InterfaceIndex,
                    name: decode(&row.Alias),
                    route: gateways.contains(&row.InterfaceIndex),
                    hardware: row.InterfaceAndOperStatusFlags._bitfield & 1 != 0,
                    value: Flow {
                        down: row.InOctets,
                        up: row.OutOctets,
                    },
                });
            }
            FreeMibTable(ptr.cast());
        }
        result
    }
    pub fn counters(index: u32, name: &str) -> Option<Flow> {
        let mut row = MIB_IF_ROW2 {
            InterfaceIndex: index,
            ..Default::default()
        };
        // Windows can reuse an index after disconnection. Check the alias before
        // accepting the counters so a different interface cannot inherit a baseline.
        if unsafe { GetIfEntry2(&mut row) } != 0
            || row.OperStatus != 1
            || decode(&row.Alias) != name
        {
            return None;
        }
        Some(Flow {
            down: row.InOctets,
            up: row.OutOctets,
        })
    }
    pub fn owners() -> Owners {
        let mut out = Owners {
            map: Default::default(),
            names: Default::default(),
            addresses: Default::default(),
        };
        // OWNER_PID rows for both address families are 32-bit aligned. The leading DWORD is the row count.
        unsafe {
            for family in [2, 23] {
                for udp in [true, false] {
                    let mut buf = vec![0u32; 4096];
                    for _ in 0..3 {
                        let mut len = (buf.len() * 4) as u32;
                        let status = if udp {
                            GetExtendedUdpTable(
                                buf.as_mut_ptr().cast(),
                                &mut len,
                                0,
                                family,
                                UDP_TABLE_OWNER_PID,
                                0,
                            )
                        } else {
                            GetExtendedTcpTable(
                                buf.as_mut_ptr().cast(),
                                &mut len,
                                0,
                                family,
                                TCP_TABLE_OWNER_PID_ALL,
                                0,
                            )
                        };
                        if status == 122 {
                            buf.resize((len as usize).div_ceil(4), 0);
                            continue;
                        }
                        if status != 0 {
                            break;
                        }
                        macro_rules! rows {
                            ($ty:ty,$ip:expr) => {{
                                let n = buf[0] as usize;
                                if n * size_of::<$ty>() > (buf.len() - 1) * 4 {
                                    break;
                                }
                                for r in
                                    std::slice::from_raw_parts(buf.as_ptr().add(1).cast::<$ty>(), n)
                                {
                                    let ip: std::net::IpAddr = $ip(r);
                                    let p = u16::from_be(r.dwLocalPort as u16);
                                    if p != 0 && r.dwOwningPid != 0 {
                                        out.addresses.insert(ip);
                                        out.map
                                            .entry((udp, ip, p))
                                            .or_default()
                                            .insert(r.dwOwningPid);
                                    }
                                }
                            }};
                        }
                        match (udp, family) {
                            (true, 2) => rows!(MIB_UDPROW_OWNER_PID, |r: &MIB_UDPROW_OWNER_PID| r
                                .dwLocalAddr
                                .to_ne_bytes()
                                .into()),
                            (true, _) => {
                                rows!(MIB_UDP6ROW_OWNER_PID, |r: &MIB_UDP6ROW_OWNER_PID| r
                                    .ucLocalAddr
                                    .into())
                            }
                            (false, 2) => {
                                rows!(MIB_TCPROW_OWNER_PID, |r: &MIB_TCPROW_OWNER_PID| r
                                    .dwLocalAddr
                                    .to_ne_bytes()
                                    .into())
                            }
                            _ => rows!(MIB_TCP6ROW_OWNER_PID, |r: &MIB_TCP6ROW_OWNER_PID| r
                                .ucLocalAddr
                                .into()),
                        }
                        break;
                    }
                }
            }
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snap != INVALID_HANDLE_VALUE {
                let mut entry = PROCESSENTRY32W {
                    dwSize: size_of::<PROCESSENTRY32W>() as u32,
                    ..Default::default()
                };
                let mut ok = Process32FirstW(snap, &mut entry);
                while ok != 0 {
                    out.names
                        .insert(entry.th32ProcessID, decode(&entry.szExeFile));
                    ok = Process32NextW(snap, &mut entry);
                }
                CloseHandle(snap);
            }
        }
        out
    }
    pub fn protect(input: &[u8], encrypt: bool) -> anyhow::Result<Vec<u8>> {
        if input.is_empty() {
            return Ok(vec![]);
        }
        let blob = CRYPT_INTEGER_BLOB {
            cbData: input.len() as u32,
            pbData: input.as_ptr().cast_mut(),
        };
        let mut out = CRYPT_INTEGER_BLOB::default();
        unsafe {
            let ok = if encrypt {
                CryptProtectData(
                    &blob,
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    1,
                    &mut out,
                )
            } else {
                CryptUnprotectData(
                    &blob,
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    1,
                    &mut out,
                )
            };
            anyhow::ensure!(ok != 0, "无法访问当前 Windows 用户的控制接口凭据");
            let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
            LocalFree(out.pbData.cast());
            Ok(v)
        }
    }
    pub fn autostart(on: bool) -> anyhow::Result<()> {
        use windows_sys::Win32::System::Registry::*;
        let mut key = null_mut();
        unsafe {
            let k = wide(r"Software\Microsoft\Windows\CurrentVersion\Run");
            anyhow::ensure!(
                RegOpenKeyExW(HKEY_CURRENT_USER, k.as_ptr(), 0, KEY_SET_VALUE, &mut key) == 0,
                "无法打开自启设置"
            );
            let name = wide("ClashFlux");
            let r = if on {
                let v = wide(&format!(
                    "\"{}\" --startup",
                    std::env::current_exe()?.display()
                ));
                RegSetValueExW(
                    key,
                    name.as_ptr(),
                    0,
                    REG_SZ,
                    v.as_ptr().cast(),
                    (v.len() * 2) as u32,
                )
            } else {
                RegDeleteValueW(key, name.as_ptr())
            };
            RegCloseKey(key);
            anyhow::ensure!(r == 0 || (!on && r == 2), "更新自启设置失败");
        }
        Ok(())
    }
}
#[cfg(windows)]
pub use win::*;
#[cfg(not(windows))]
pub fn owners() -> Owners {
    Owners {
        map: Default::default(),
        names: Default::default(),
        addresses: Default::default(),
    }
}
#[cfg(not(windows))]
pub fn adapters() -> Vec<Adapter> {
    std::fs::read_to_string("/proc/net/dev")
        .unwrap_or_default()
        .lines()
        .filter_map(|line| {
            let (name, fields) = line.split_once(':')?;
            let name = name.trim();
            if name == "lo" {
                return None;
            }
            let mut iter = fields.split_whitespace();
            Some(Adapter {
                name: name.into(),
                route: false,
                hardware: !name.starts_with("tun"),
                value: Flow {
                    down: iter.next()?.parse().ok()?,
                    up: iter.nth(7)?.parse().ok()?,
                },
            })
        })
        .collect()
}
#[cfg(not(windows))]
pub fn autostart(_: bool) -> anyhow::Result<()> {
    anyhow::bail!("请使用桌面环境配置自启")
}
#[cfg(not(windows))]
pub fn protect(input: &[u8], _: bool) -> anyhow::Result<Vec<u8>> {
    anyhow::ensure!(
        input.is_empty(),
        "Linux 请通过 CLASHFLUX_SECRET 环境变量提供凭据"
    );
    Ok(vec![])
}

/// Share system font pages with the OS instead of copying entire CJK font
/// collections to the process heap on every window open.
pub fn font_blob(path: &str) -> Option<eframe::egui::epaint::text::Blob> {
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        struct FontFile {
            bytes: memmap2::Mmap,
            _file: std::fs::File,
        }
        impl AsRef<[u8]> for FontFile {
            fn as_ref(&self) -> &[u8] {
                &self.bytes
            }
        }
        // FILE_SHARE_READ | FILE_SHARE_DELETE. Deny concurrent writes while
        // allowing Windows to replace the file without mutating our mapping.
        if let Ok(file) = std::fs::File::options()
            .read(true)
            .share_mode(1 | 4)
            .open(path)
        {
            // SAFETY: keep the write-denying handle for the mapping's lifetime.
            if let Ok(bytes) = unsafe { memmap2::Mmap::map(&file) } {
                return Some(std::sync::Arc::new(FontFile { bytes, _file: file }));
            }
        }
    }
    Some(std::sync::Arc::new(std::fs::read(path).ok()?))
}
