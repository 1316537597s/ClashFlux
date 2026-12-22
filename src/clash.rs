use crate::model::{Raw, Sub};
use anyhow::{Result, anyhow, bail, ensure};
use http_body_util::{BodyExt, Empty, Limited};
use hyper::{Request, body::Bytes, client::conn::http1};
use hyper_util::rt::TokioIo;
use serde::Deserialize;
use std::{net::SocketAddr, path::PathBuf, time::Duration};
use tokio::io::{AsyncRead, AsyncWrite};

#[derive(Deserialize, Default)]
#[serde(default)]
struct Profile {
    uid: String,
    name: Option<String>,
    r#type: String,
    extra: Option<Extra>,
    updated: Option<i64>,
}
#[derive(Deserialize, Default)]
#[serde(default)]
struct Extra {
    upload: u64,
    download: u64,
    total: u64,
    expire: i64,
}
#[derive(Deserialize)]
struct Profiles {
    current: Option<String>,
    items: Vec<Profile>,
}

fn verge() -> Option<PathBuf> {
    #[cfg(windows)]
    let root = PathBuf::from(std::env::var_os("APPDATA")?);
    #[cfg(not(windows))]
    let root = PathBuf::from(std::env::var_os("HOME")?).join(".local/share");
    Some(root.join("io.github.clash-verge-rev.clash-verge-rev"))
}
fn decode_profiles(bytes: &[u8]) -> Option<Vec<Sub>> {
    // Only the visible metadata is carried out of this function. Never propagate YAML errors containing lines from profiles.
    let profiles = serde_yaml_ng::from_slice::<Profiles>(bytes).ok()?;
    let mut list = Vec::new();
    for p in profiles.items {
        if p.r#type != "remote" {
            continue;
        }
        let e = p.extra.unwrap_or_default();
        let name = p
            .name
            .filter(|s| !s.contains("://"))
            .unwrap_or_else(|| "订阅".into());
        list.push(Sub {
            active: profiles.current.as_ref() == Some(&p.uid),
            uid: p.uid,
            name,
            used: e.upload.saturating_add(e.download),
            total: e.total,
            expire: e.expire,
            updated: p.updated.unwrap_or(0),
        });
    }
    list.sort_by_key(|s| !s.active);
    Some(list)
}
pub fn profiles() -> Option<Vec<Sub>> {
    decode_profiles(&std::fs::read(verge()?.join("profiles.yaml")).ok()?)
}

pub fn address(s: &str) -> Result<SocketAddr> {
    let s = s
        .trim()
        .strip_prefix("http://")
        .unwrap_or(s.trim())
        .trim_end_matches('/');
    let s = s
        .strip_prefix("localhost:")
        .map_or_else(|| s.to_owned(), |p| format!("127.0.0.1:{p}"));
    let addr: SocketAddr = s
        .parse()
        .map_err(|_| anyhow!("请输入本机控制地址，例如 127.0.0.1:9090"))?;
    ensure!(
        addr.ip().is_loopback() && addr.port() != 0,
        "仅允许本机回环地址"
    );
    Ok(addr)
}
pub enum Controller {
    Http(SocketAddr, String),
    #[cfg(windows)]
    Pipe(PathBuf),
    #[cfg(unix)]
    Unix(PathBuf),
}
#[derive(Deserialize, Default)]
#[serde(default, rename_all = "kebab-case")]
struct VergeConfig {
    external_controller: Option<String>,
    external_controller_pipe: Option<String>,
    external_controller_unix: Option<String>,
    secret: Option<String>,
}
#[cfg(unix)]
fn current_uid() -> Option<String> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    status
        .lines()
        .find_map(|line| line.strip_prefix("Uid:"))?
        .split_whitespace()
        .next()
        .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
        .map(str::to_owned)
}
pub fn discover(endpoint: &str, secret: &str) -> Result<Controller> {
    if !endpoint.trim().is_empty() {
        return Ok(Controller::Http(address(endpoint)?, secret.into()));
    }
    let cfg = verge()
        .and_then(|p| std::fs::read(p.join("clash-verge.yaml")).ok())
        .and_then(|v| serde_yaml_ng::from_slice::<VergeConfig>(&v).ok())
        .unwrap_or_default();
    #[cfg(windows)]
    {
        // Verge can switch the runtime pipe name between sidecar and service mode.
        let mut pipes = std::fs::read_dir(r"\\.\pipe\")
            .into_iter()
            .flatten()
            .flatten()
            .filter(|p| p.file_name().to_string_lossy().starts_with("verge-mihomo-"))
            .map(|p| p.path())
            .collect::<Vec<_>>();
        if let Some(p) = cfg.external_controller_pipe.map(PathBuf::from)
            && pipes.contains(&p)
        {
            return Ok(Controller::Pipe(p));
        }
        if pipes.len() == 1 {
            return Ok(Controller::Pipe(pipes.remove(0)));
        }
    }
    #[cfg(unix)]
    {
        // Prefer the active Clash Verge service-mode socket over stale sidecar sockets.
        let mut candidates = Vec::new();
        if let Some(uid) = current_uid() {
            candidates.push(PathBuf::from(format!(
                "/run/clash-verge-service/users/{uid}/verge-mihomo.sock"
            )));
        }
        if let Some(raw) = cfg
            .external_controller_unix
            .filter(|s| !s.trim().is_empty())
        {
            candidates.push(PathBuf::from(raw.trim()));
        }
        if let Some(dir) = verge() {
            candidates.push(dir.join("verge-mihomo.sock"));
        }
        candidates.push(PathBuf::from("/tmp/verge/verge-mihomo.sock"));
        let mut seen = std::collections::HashSet::new();
        for path in candidates {
            if seen.insert(path.clone())
                && path.exists()
                && std::os::unix::net::UnixStream::connect(&path).is_ok()
            {
                return Ok(Controller::Unix(path));
            }
        }
    }
    if let Some(s) = cfg.external_controller
        && let Ok(addr) = address(&s)
    {
        return Ok(Controller::Http(addr, cfg.secret.unwrap_or_default()));
    }
    Ok(Controller::Http(address("127.0.0.1:9090")?, String::new()))
}
impl Controller {
    pub fn source(&self) -> PathBuf {
        match self {
            Self::Http(addr, _) => addr.to_string().into(),
            #[cfg(windows)]
            Self::Pipe(path) => path.clone(),
            #[cfg(unix)]
            Self::Unix(path) => path.clone(),
        }
    }
    pub fn name(&self) -> &'static str {
        match self {
            Self::Http(..) => "本机 HTTP",
            #[cfg(windows)]
            Self::Pipe(_) => "Verge 命名管道",
            #[cfg(unix)]
            Self::Unix(_) => "Verge Unix 套接字",
        }
    }
    pub async fn read(&self) -> Result<Vec<Raw>> {
        tokio::time::timeout(Duration::from_millis(1500), async {
            match self {
                Self::Http(addr, secret) => {
                    let stream = tokio::net::TcpStream::connect(addr)
                        .await
                        .map_err(|_| anyhow!("未连接，请启动 Clash 或检查控制端口"))?;
                    request(stream, &addr.to_string(), secret).await
                }
                #[cfg(windows)]
                Self::Pipe(path) => {
                    let stream = tokio::net::windows::named_pipe::ClientOptions::new()
                        .security_qos_flags(0)
                        .open(path)
                        .map_err(|_| anyhow!("Verge 管道不可用，正在重新检测"))?;
                    request(stream, "localhost", "").await
                }
                #[cfg(unix)]
                Self::Unix(path) => {
                    let stream = tokio::net::UnixStream::connect(path)
                        .await
                        .map_err(|_| anyhow!("Verge 套接字不可用，正在重新检测"))?;
                    request(stream, "localhost", "").await
                }
            }
        })
        .await
        .map_err(|_| anyhow!("控制接口超时"))?
    }
}
async fn request<S: AsyncRead + AsyncWrite + Unpin + Send + 'static>(
    io: S,
    host: &str,
    secret: &str,
) -> Result<Vec<Raw>> {
    let (mut sender, conn) = http1::handshake(TokioIo::new(io))
        .await
        .map_err(|_| anyhow!("控制接口握手失败"))?;
    let conn = tokio::spawn(conn);
    struct Abort(tokio::task::AbortHandle);
    impl Drop for Abort {
        fn drop(&mut self) {
            self.0.abort()
        }
    }
    let _guard = Abort(conn.abort_handle());
    let mut req = Request::get("/connections")
        .header("Host", host)
        .header("Connection", "close");
    if !secret.is_empty() {
        req = req.header("Authorization", format!("Bearer {secret}"))
    }
    let res = sender
        .send_request(
            req.body(Empty::<Bytes>::new())
                .map_err(|_| anyhow!("请检查控制接口凭据格式"))?,
        )
        .await
        .map_err(|_| anyhow!("请检查端口是否为 Clash 控制接口"))?;
    match res.status().as_u16() {
        200 => {}
        401 | 403 => bail!("认证失败，请检查控制接口 Secret"),
        _ => bail!("控制接口返回 HTTP {}", res.status().as_u16()),
    }
    let bytes = Limited::new(res.into_body(), 32 * 1024 * 1024)
        .collect()
        .await
        .map_err(|_| anyhow!("无法读取连接列表"))?
        .to_bytes();
    #[derive(Deserialize)]
    struct Snapshot {
        #[serde(deserialize_with = "list")]
        connections: Vec<Raw>,
    }
    fn list<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<Raw>, D::Error> {
        Ok(Option::<Vec<Raw>>::deserialize(d)?.unwrap_or_default())
    }
    Ok(serde_json::from_slice::<Snapshot>(&bytes)
        .map_err(|_| anyhow!("无法识别连接列表格式"))?
        .connections)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_controllers_only() {
        for raw in [
            "0.0.0.0:80",
            "192.0.2.1:9999",
            "https://example.org",
            "127.0.0.1:0",
            "localhost:8080/other",
        ] {
            assert!(address(raw).is_err());
        }
        for raw in ["http://localhost:9090/", "[::1]:9090", "127.0.0.1:9090"] {
            assert!(address(raw).is_ok())
        }
    }
    #[test]
    fn subscriptions_by_id() {
        let yaml=b"current: b\nitems:\n  - {type: remote, uid: a, name: Example}\n  - {type: remote, uid: b, name: Example, extra: {total: 20, upload: 10, download: 3}}\n  - {type: local, uid: c}";
        let items = decode_profiles(yaml).unwrap();
        assert_eq!(items.len(), 2);
        assert!(items[0].active);
        assert_eq!(items[0].left(), Some(7));
        assert_eq!(items[1].left(), None);
        assert_ne!(items[0].uid, items[1].uid);
    }
    #[test]
    fn read_only_http() {
        use std::io::{BufRead, Write};
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        for (code, body, ok) in [
            (200, r#"{"connections":null}"#, true),
            (200, r#"{"connections":[]}"#, true),
            (401, "", false),
            (302, "", false),
            (200, "{}", false),
        ] {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let addr = listener.local_addr().unwrap();
            let server = std::thread::spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                let lines = std::io::BufReader::new(&stream)
                    .lines()
                    .map_while(Result::ok)
                    .take_while(|l| !l.is_empty())
                    .collect::<Vec<_>>();
                assert_eq!(lines[0], "GET /connections HTTP/1.1");
                assert!(
                    lines
                        .iter()
                        .any(|l| l.to_lowercase() == "authorization: bearer fixture")
                );
                write!(
                    stream,
                    "HTTP/1.1 {code} ok\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
                .unwrap();
            });
            let res = rt.block_on(Controller::Http(addr, "fixture".into()).read());
            server.join().unwrap();
            assert_eq!(res.is_ok(), ok);
            if let Err(e) = res {
                assert!(!e.to_string().contains("fixture"));
            }
        }
    }
    #[cfg(unix)]
    #[test]
    fn read_only_unix_socket() {
        use std::io::{BufRead, Write};
        use std::os::unix::net::UnixListener;
        let path = std::env::temp_dir().join(format!("clashflux-test-{}.sock", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path).unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let lines = std::io::BufReader::new(&stream)
                .lines()
                .map_while(Result::ok)
                .take_while(|l| !l.is_empty())
                .collect::<Vec<_>>();
            assert_eq!(lines[0], "GET /connections HTTP/1.1");
            let body = r#"{"connections":[]}"#;
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        });
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let res = rt.block_on(Controller::Unix(path.clone()).read()).unwrap();
        server.join().unwrap();
        let _ = std::fs::remove_file(&path);
        assert!(res.is_empty());
    }
}
