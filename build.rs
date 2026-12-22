fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=CARGO_PKG_VERSION");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    windows_resources::embed();
}

mod windows_resources {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    pub fn embed() {
        let out_dir = PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR missing"));
        let ico_path = out_dir.join("clashflux.ico");
        let rc_path = out_dir.join("clashflux.rc");
        let res_path = out_dir.join("clashflux.res");

        let ico = build_ico(&[16, 24, 32, 48, 64, 256]);
        fs::write(&ico_path, ico).expect("failed to write clashflux.ico");

        let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "1.0.0".into());
        let mut parts = version.split('.').map(|p| {
            p.split('-')
                .next()
                .unwrap_or("0")
                .parse::<u16>()
                .unwrap_or(0)
        });
        let major = parts.next().unwrap_or(1);
        let minor = parts.next().unwrap_or(0);
        let patch = parts.next().unwrap_or(0);

        let rc = format!(
            r#"1 ICON "clashflux.ico"

1 VERSIONINFO
FILEVERSION {major},{minor},{patch},0
PRODUCTVERSION {major},{minor},{patch},0
FILEFLAGSMASK 0x3fL
FILEFLAGS 0x0L
FILEOS 0x40004L
FILETYPE 0x1L
FILESUBTYPE 0x0L
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040904b0"
        BEGIN
            VALUE "CompanyName", "1316537597s"
            VALUE "FileDescription", "ClashFlux - Desktop Traffic Monitor for Clash Verge and Mihomo"
            VALUE "FileVersion", "{version}"
            VALUE "InternalName", "ClashFlux"
            VALUE "LegalCopyright", "Copyright (c) 2026 1316537597s (MIT License)"
            VALUE "OriginalFilename", "ClashFlux.exe"
            VALUE "ProductName", "ClashFlux"
            VALUE "ProductVersion", "{version}"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x0409, 1200
    END
END
"#
        );
        fs::write(&rc_path, rc).expect("failed to write clashflux.rc");

        let rc_exe = find_rc_exe().expect(
            "Windows SDK rc.exe not found; install Windows 10/11 SDK to embed EXE icon/metadata",
        );
        let status = Command::new(&rc_exe)
            .arg("/nologo")
            .arg("/fo")
            .arg(&res_path)
            .arg(&rc_path)
            .current_dir(&out_dir)
            .status()
            .expect("failed to execute rc.exe");
        assert!(status.success(), "rc.exe failed with status {status}");

        println!("cargo:rustc-link-arg-bin=ClashFlux={}", res_path.display());
    }

    fn find_rc_exe() -> Option<PathBuf> {
        if Command::new("rc.exe").arg("/?").output().is_ok() {
            return Some(PathBuf::from("rc.exe"));
        }

        let arch = match std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
            Ok("aarch64") => "arm64",
            Ok("x86") => "x86",
            _ => "x64",
        };
        let mut candidates = Vec::new();
        for env_key in ["WindowsSdkDir", "ProgramFiles(x86)", "ProgramFiles"] {
            let Some(base) = std::env::var_os(env_key) else {
                continue;
            };
            let kits_bin = if env_key == "WindowsSdkDir" {
                PathBuf::from(base).join("bin")
            } else {
                PathBuf::from(base)
                    .join("Windows Kits")
                    .join("10")
                    .join("bin")
            };
            if let Ok(entries) = fs::read_dir(&kits_bin) {
                for entry in entries.flatten() {
                    let path = entry.path().join(arch).join("rc.exe");
                    if path.is_file() {
                        candidates.push(path);
                    }
                }
            }
            let direct = kits_bin.join(arch).join("rc.exe");
            if direct.is_file() {
                candidates.push(direct);
            }
        }
        candidates.sort();
        candidates.pop().filter(|p| Path::new(p).is_file())
    }

    /// Same folded blue-teal ribbon logo as `src/desktop.rs::logo`.
    fn render_logo(n: usize) -> Vec<u8> {
        let mut pixels = Vec::with_capacity(n * n * 4);
        let triangles = [
            ([(0.02, 0.83), (0.50, 0.45), (0.22, 0.16)], [74, 110, 244]),
            ([(0.22, 0.16), (0.50, 0.45), (0.75, 0.38)], [101, 149, 255]),
            ([(0.02, 0.83), (0.50, 0.45), (0.31, 0.49)], [122, 180, 255]),
            ([(0.25, 0.62), (0.50, 0.55), (0.78, 0.84)], [38, 203, 165]),
            ([(0.50, 0.55), (0.78, 0.84), (0.98, 0.17)], [21, 184, 161]),
            ([(0.50, 0.55), (0.98, 0.17), (0.69, 0.51)], [100, 214, 228]),
        ];
        let cross = |(a, b): (f32, f32), (c, d): (f32, f32), u: f32, v: f32| {
            (c - a) * (v - b) - (d - b) * (u - a)
        };
        let inside = |t: [(f32, f32); 3], u: f32, v: f32| {
            let x = cross(t[0], t[1], u, v);
            let y = cross(t[1], t[2], u, v);
            let z = cross(t[2], t[0], u, v);
            (x >= 0. && y >= 0. && z >= 0.) || (x <= 0. && y <= 0. && z <= 0.)
        };
        for py in 0..n {
            for px in 0..n {
                let mut sum = [0u32; 4];
                for sy in 0..3 {
                    for sx in 0..3 {
                        let u = (px as f32 + (sx as f32 + 0.5) / 3.) / n as f32;
                        let v = (py as f32 + (sy as f32 + 0.5) / 3.) / n as f32;
                        if let Some((_, c)) = triangles.iter().rev().find(|(t, _)| inside(*t, u, v))
                        {
                            for k in 0..3 {
                                sum[k] += c[k];
                            }
                            sum[3] += 255;
                        }
                    }
                }
                let a = (sum[3] / 9) as u8;
                let hits = (sum[3] / 255).max(1);
                pixels.extend([
                    (sum[0] / hits) as u8,
                    (sum[1] / hits) as u8,
                    (sum[2] / hits) as u8,
                    a,
                ]);
            }
        }
        pixels
    }

    fn build_ico(sizes: &[usize]) -> Vec<u8> {
        let images: Vec<(usize, Vec<u8>)> = sizes
            .iter()
            .map(|&n| {
                let rgba = render_logo(n);
                let data = if n >= 256 {
                    encode_png(n as u32, n as u32, &rgba)
                } else {
                    encode_bmp_dib(n, &rgba)
                };
                (n, data)
            })
            .collect();

        let count = images.len() as u16;
        let mut out = Vec::new();
        out.extend_from_slice(&0u16.to_le_bytes()); // reserved
        out.extend_from_slice(&1u16.to_le_bytes()); // type = ICO
        out.extend_from_slice(&count.to_le_bytes());

        let mut offset = 6u32 + (images.len() as u32) * 16;
        for (n, data) in &images {
            let dim = if *n >= 256 { 0u8 } else { *n as u8 };
            out.push(dim); // width
            out.push(dim); // height
            out.push(0); // color count
            out.push(0); // reserved
            out.extend_from_slice(&1u16.to_le_bytes()); // planes
            out.extend_from_slice(&32u16.to_le_bytes()); // bit count
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(&offset.to_le_bytes());
            offset += data.len() as u32;
        }
        for (_, data) in images {
            out.extend_from_slice(&data);
        }
        out
    }

    fn encode_bmp_dib(n: usize, rgba: &[u8]) -> Vec<u8> {
        let mask_stride = n.div_ceil(32) * 4;
        let pixel_bytes = n * n * 4;
        let mask_bytes = mask_stride * n;
        let mut out = Vec::with_capacity(40 + pixel_bytes + mask_bytes);

        // BITMAPINFOHEADER (height is doubled for XOR + AND masks)
        out.extend_from_slice(&40u32.to_le_bytes());
        out.extend_from_slice(&(n as i32).to_le_bytes());
        out.extend_from_slice(&((n * 2) as i32).to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&32u16.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&((pixel_bytes + mask_bytes) as u32).to_le_bytes());
        out.extend_from_slice(&0i32.to_le_bytes());
        out.extend_from_slice(&0i32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());

        // Bottom-up BGRA XOR bitmap
        for y in (0..n).rev() {
            for x in 0..n {
                let idx = (y * n + x) * 4;
                out.extend_from_slice(&[rgba[idx + 2], rgba[idx + 1], rgba[idx], rgba[idx + 3]]);
            }
        }
        // Bottom-up 1bpp AND transparency mask
        for y in (0..n).rev() {
            let mut row = vec![0u8; mask_stride];
            for x in 0..n {
                let a = rgba[(y * n + x) * 4 + 3];
                if a == 0 {
                    row[x / 8] |= 1 << (7 - (x % 8));
                }
            }
            out.extend_from_slice(&row);
        }
        out
    }

    fn encode_png(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
        let mut raw = Vec::with_capacity((w as usize * 4 + 1) * h as usize);
        for y in 0..h as usize {
            raw.push(0); // filter type 0 (None)
            let row = y * w as usize * 4;
            raw.extend_from_slice(&rgba[row..row + w as usize * 4]);
        }

        // Valid zlib stream using uncompressed DEFLATE blocks.
        let mut zlib = Vec::with_capacity(raw.len() + 64);
        zlib.push(0x78);
        zlib.push(0x01);
        let chunks: Vec<&[u8]> = raw.chunks(65_535).collect();
        for (idx, chunk) in chunks.iter().enumerate() {
            let is_last = u8::from(idx + 1 == chunks.len());
            zlib.push(is_last);
            let len = chunk.len() as u16;
            zlib.extend_from_slice(&len.to_le_bytes());
            zlib.extend_from_slice(&(!len).to_le_bytes());
            zlib.extend_from_slice(chunk);
        }
        zlib.extend_from_slice(&adler32(&raw).to_be_bytes());

        let mut png = Vec::with_capacity(zlib.len() + 64);
        png.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);

        let mut ihdr = Vec::with_capacity(13);
        ihdr.extend_from_slice(&w.to_be_bytes());
        ihdr.extend_from_slice(&h.to_be_bytes());
        ihdr.extend_from_slice(&[8, 6, 0, 0, 0]); // 8-bit RGBA
        push_chunk(&mut png, *b"IHDR", &ihdr);
        push_chunk(&mut png, *b"IDAT", &zlib);
        push_chunk(&mut png, *b"IEND", &[]);
        png
    }

    fn push_chunk(out: &mut Vec<u8>, kind: [u8; 4], data: &[u8]) {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let start = out.len();
        out.extend_from_slice(&kind);
        out.extend_from_slice(data);
        let crc = crc32(&out[start..]);
        out.extend_from_slice(&crc.to_be_bytes());
    }

    fn crc32(bytes: &[u8]) -> u32 {
        let mut crc = 0xFFFF_FFFFu32;
        for &b in bytes {
            crc ^= u32::from(b);
            for _ in 0..8 {
                let mask = (crc & 1).wrapping_neg();
                crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
            }
        }
        !crc
    }

    fn adler32(bytes: &[u8]) -> u32 {
        let mut a = 1u32;
        let mut b = 0u32;
        for &byte in bytes {
            a = (a + u32::from(byte)) % 65_521;
            b = (b + a) % 65_521;
        }
        (b << 16) | a
    }
}
