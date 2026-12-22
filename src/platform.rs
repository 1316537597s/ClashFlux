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
    pub fn sync_autostart() {
        use windows_sys::Win32::System::Registry::*;
        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        let expected = format!("\"{}\" --startup", exe.display());
        let mut key = null_mut();
        let needs_update = unsafe {
            let k = wide(r"Software\Microsoft\Windows\CurrentVersion\Run");
            if RegOpenKeyExW(HKEY_CURRENT_USER, k.as_ptr(), 0, KEY_READ, &mut key) != 0 {
                true
            } else {
                let name = wide("ClashFlux");
                let mut kind = 0u32;
                let mut bytes = 0u32;
                let ok = RegQueryValueExW(
                    key,
                    name.as_ptr(),
                    null_mut(),
                    &mut kind,
                    null_mut(),
                    &mut bytes,
                ) == 0
                    && kind == REG_SZ
                    && bytes >= 2;
                let current = if ok {
                    let mut buf = vec![0u16; (bytes as usize).div_ceil(2)];
                    if RegQueryValueExW(
                        key,
                        name.as_ptr(),
                        null_mut(),
                        &mut kind,
                        buf.as_mut_ptr().cast(),
                        &mut bytes,
                    ) == 0
                    {
                        Some(decode(&buf))
                    } else {
                        None
                    }
                } else {
                    None
                };
                RegCloseKey(key);
                current.as_deref() != Some(expected.as_str())
            }
        };
        if needs_update {
            let _ = autostart(true);
        }
    }
    pub fn open_folder(dir: &std::path::Path) {
        if dir.exists() {
            let _ = std::process::Command::new("explorer").arg(dir).spawn();
        }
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
fn default_route_interfaces() -> std::collections::HashSet<String> {
    let mut set = std::collections::HashSet::new();
    let Ok(text) = std::fs::read_to_string("/proc/net/route") else {
        return set;
    };
    for line in text.lines().skip(1) {
        let mut cols = line.split_whitespace();
        let (Some(iface), Some(dest), _, Some(flags)) =
            (cols.next(), cols.next(), cols.next(), cols.next())
        else {
            continue;
        };
        if dest == "00000000" && u32::from_str_radix(flags, 16).is_ok_and(|f| f & 0x2 != 0) {
            set.insert(iface.to_owned());
        }
    }
    set
}
#[cfg(not(windows))]
pub fn adapters() -> Vec<Adapter> {
    let gateways = default_route_interfaces();
    let has_sys_net = std::path::Path::new("/sys/class/net").is_dir();
    std::fs::read_to_string("/proc/net/dev")
        .unwrap_or_default()
        .lines()
        .filter_map(|line| {
            let (name, fields) = line.split_once(':')?;
            let name = name.trim();
            if name == "lo" {
                return None;
            }
            if has_sys_net {
                let state = std::fs::read_to_string(format!("/sys/class/net/{name}/operstate"))
                    .unwrap_or_default();
                if matches!(state.trim(), "down" | "notpresent" | "lowerlayerdown") {
                    return None;
                }
            }
            let hardware = if has_sys_net {
                std::path::Path::new(&format!("/sys/class/net/{name}/device")).exists()
            } else {
                !(name.starts_with("tun")
                    || name.starts_with("docker")
                    || name.starts_with("br-")
                    || name.starts_with("veth"))
            };
            let mut iter = fields.split_whitespace();
            Some(Adapter {
                name: name.into(),
                route: gateways.contains(name),
                hardware,
                value: Flow {
                    down: iter.next()?.parse().ok()?,
                    up: iter.nth(7)?.parse().ok()?,
                },
            })
        })
        .collect()
}
#[cfg(not(windows))]
fn desktop_autostart_path() -> Option<std::path::PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .filter(|v| !v.is_empty())
                .map(|h| std::path::PathBuf::from(h).join(".config"))
        })?;
    Some(base.join("autostart").join("clashflux.desktop"))
}
#[cfg(not(windows))]
pub fn autostart(on: bool) -> anyhow::Result<()> {
    let path =
        desktop_autostart_path().ok_or_else(|| anyhow::anyhow!("无法确定当前用户的自启目录"))?;
    if !on {
        if let Err(e) = std::fs::remove_file(&path)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            return Err(e.into());
        }
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let exe = std::env::current_exe()?;
    let escaped = exe
        .to_string_lossy()
        .replace('\\', "\\\\")
        .replace('"', "\\\"");
    let content = format!(
        "[Desktop Entry]\nType=Application\nVersion=1.0\nName=ClashFlux\nComment=Desktop Traffic Monitor for Clash Verge and Mihomo\nExec=\"{escaped}\" --startup\nTerminal=false\nX-GNOME-Autostart-enabled=true\n"
    );
    std::fs::write(&path, content)?;
    Ok(())
}
#[cfg(not(windows))]
pub fn sync_autostart() {
    let Some(path) = desktop_autostart_path() else {
        return;
    };
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let escaped = exe
        .to_string_lossy()
        .replace('\\', "\\\\")
        .replace('"', "\\\"");
    let expected = format!("Exec=\"{escaped}\" --startup");
    let matches = std::fs::read_to_string(&path)
        .map(|s| s.lines().any(|l| l == expected))
        .unwrap_or(false);
    if !matches {
        let _ = autostart(true);
    }
}
#[cfg(not(windows))]
pub fn open_folder(dir: &std::path::Path) {
    if dir.exists() {
        let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
    }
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
    struct FontFile {
        bytes: memmap2::Mmap,
        _file: std::fs::File,
    }
    impl AsRef<[u8]> for FontFile {
        fn as_ref(&self) -> &[u8] {
            &self.bytes
        }
    }
    #[cfg(windows)]
    let file = {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_SHARE_READ | FILE_SHARE_DELETE. Deny concurrent writes while
        // allowing Windows to replace the file without mutating our mapping.
        std::fs::File::options()
            .read(true)
            .share_mode(1 | 4)
            .open(path)
            .ok()
    };
    #[cfg(not(windows))]
    let file = std::fs::File::open(path).ok();
    if let Some(file) = file {
        // SAFETY: system font files are immutable; handle stays alive for mapping lifetime.
        if let Ok(bytes) = unsafe { memmap2::Mmap::map(&file) } {
            return Some(std::sync::Arc::new(FontFile { bytes, _file: file }));
        }
    }
    Some(std::sync::Arc::new(std::fs::read(path).ok()?))
}
