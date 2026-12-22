use chrono::{Datelike, Duration, Local, NaiveDate};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

pub const SCOPES: [&str; 3] = ["网卡", "代理", "直连"];
pub const DIMENSIONS: [&str; 6] = [
    "每日流量汇总",
    "每日应用统计",
    "每日网站统计",
    "每日节点统计",
    "分钟级流量趋势",
    "连接历史明细",
];
pub const PERIODS: [&str; 4] = ["今日", "本周", "本月", "历史累计"];
pub const UNKNOWN: &str = "未知应用";

#[derive(Clone, Default, Copy, PartialEq, Debug)]
pub struct Flow {
    pub down: u64,
    pub up: u64,
}
impl Flow {
    pub fn total(self) -> u64 {
        self.down.saturating_add(self.up)
    }
    pub fn delta(self, old: Self) -> Self {
        Self {
            down: self.down.saturating_sub(old.down),
            up: self.up.saturating_sub(old.up),
        }
    }
    pub fn rate(self, sec: f64) -> Self {
        Self {
            down: (self.down as f64 / sec) as u64,
            up: (self.up as f64 / sec) as u64,
        }
    }
}
impl std::ops::AddAssign for Flow {
    fn add_assign(&mut self, o: Self) {
        self.down = self.down.saturating_add(o.down);
        self.up = self.up.saturating_add(o.up);
    }
}
pub fn bytes(v: u64) -> String {
    let mut n = v as f64;
    let mut unit = "B";
    for u in ["KB", "MB", "GB", "TB", "PB"] {
        if n < 1024. {
            break;
        }
        n /= 1024.;
        unit = u;
    }
    if unit == "B" {
        format!("{v} B")
    } else {
        format!("{n:.2} {unit}")
    }
}
pub fn speed(v: u64) -> String {
    format!("{}/s", bytes(v))
}
pub fn starts(day: NaiveDate) -> [NaiveDate; 4] {
    [
        day,
        day - Duration::days(day.weekday().num_days_from_monday() as i64),
        day.with_day(1).unwrap(),
        NaiveDate::from_ymd_opt(1970, 1, 1).unwrap(),
    ]
}
pub fn now() -> i64 {
    Local::now().timestamp()
}
pub fn root_domain(host: &str) -> &str {
    if host.parse::<std::net::IpAddr>().is_ok() {
        return host;
    }
    psl::domain_str(host).unwrap_or(host)
}

#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(default)]
pub struct Config {
    pub theme: usize,
    pub adapter: String,
    pub endpoint: String,
    pub tray: bool,
    pub taskbar: bool,
    pub floating: bool,
    pub background: bool,
    pub autostart: bool,
    pub hidden: bool,
    pub bar: Widget,
    pub float: Widget,
    pub float_pos: Option<[i32; 2]>,
    pub float_locked: bool,
    pub window_size: Option<[f32; 2]>,
    // -1 永久，0 不保存，正数按自然日计。
    pub days: [i32; 6],
    pub alerts: [bool; 5],
    pub limits: [f64; 5],
    pub resets: HashMap<String, u32>,
}
#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(default)]
pub struct Widget {
    pub items: [bool; 7],
    pub size: u32,
    pub colors: [[u8; 3]; 2],
    pub unit: usize,
    pub font: String,
}
impl Default for Widget {
    fn default() -> Self {
        Self {
            items: [true, true, false, false, false, false, false],
            size: 13,
            colors: [[78, 140, 255], [31, 202, 158]],
            unit: 0,
            font: "Segoe UI".into(),
        }
    }
}
impl Default for Config {
    fn default() -> Self {
        Self {
            theme: 0,
            adapter: String::new(),
            endpoint: String::new(),
            tray: true,
            taskbar: cfg!(windows),
            floating: false,
            background: true,
            autostart: false,
            hidden: false,
            bar: Widget::default(),
            float: Widget {
                size: 14,
                ..Default::default()
            },
            float_pos: None,
            float_locked: false,
            window_size: None,
            days: [-1, -1, 90, -1, 7, 0],
            alerts: [false; 5],
            limits: [5., 80., 1., 10., 3.],
            resets: HashMap::new(),
        }
    }
}
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Metadata {
    pub network: String,
    pub host: String,
    pub sniff_host: String,
    #[serde(rename = "destinationIP")]
    pub ip: Option<String>,
    pub destination_port: serde_json::Value,
    #[serde(rename = "sourceIP")]
    pub source: Option<String>,
    pub source_port: serde_json::Value,
    pub process: String,
    pub process_path: String,
}
pub fn port(v: &serde_json::Value) -> u16 {
    v.as_str()
        .and_then(|s| s.parse().ok())
        .or_else(|| u16::try_from(v.as_u64()?).ok())
        .unwrap_or(0)
}
#[derive(Deserialize, Default)]
pub struct Raw {
    pub id: String,
    pub metadata: Metadata,
    pub upload: u64,
    pub download: u64,
    pub chains: Option<Vec<String>>,
    #[serde(default)]
    pub rule: String,
    #[serde(default)]
    pub start: String,
}
#[derive(Clone, Default)]
pub struct Row {
    pub id: String,
    pub scope: usize,
    pub app: String,
    pub host: String,
    pub node: String,
    pub ip: String,
    pub port: u16,
    pub net: String,
    pub rule: String,
    pub start: i64,
    pub seen: i64,
    pub counter: Flow,
    pub flow: Flow,
    pub rate: Flow,
}
#[derive(Default)]
pub struct FrameData {
    pub rows: Vec<Row>,
    pub totals: [Flow; 3],
    pub rates: [Option<Flow>; 3],
}
#[derive(Default)]
pub struct Tracker {
    previous: HashMap<String, (Flow, String)>,
    last_ok: Option<std::time::Instant>,
    previous_adapter: Option<(String, Flow, std::time::Instant)>,
    retry_lookup: Option<std::time::Instant>,
}
impl Tracker {
    pub fn reset_clash(&mut self) {
        self.last_ok = None;
        self.previous.clear();
    }
    pub fn adapter(&mut self, name: &str, val: Flow, data: &mut FrameData) {
        let t = std::time::Instant::now();
        if let Some((n, old, at)) = self.previous_adapter.replace((name.into(), val, t))
            && name == n
        {
            let elapsed = t.duration_since(at).as_secs_f64().max(0.01);
            data.totals[0] = val.delta(old);
            if elapsed < 5. {
                data.rates[0] = Some(data.totals[0].rate(elapsed));
            }
        }
    }
    pub fn sample(&mut self, raw: Vec<Raw>, data: &mut FrameData) {
        let at = std::time::Instant::now();
        let sec = self
            .last_ok
            .replace(at)
            .map(|t| at.duration_since(t).as_secs_f64().max(0.01));
        let mut next = HashMap::new();
        let mut owners = None;
        let retry = self.retry_lookup.is_none_or(|due| at >= due);
        if retry {
            self.retry_lookup = Some(at + std::time::Duration::from_secs(10));
        }
        for r in raw {
            if r.id.is_empty() || next.contains_key(&r.id) {
                continue;
            }
            let meta = r.metadata;
            let chain = r.chains.unwrap_or_default();
            let has = |name: &str| chain.iter().any(|s| s.eq_ignore_ascii_case(name));
            let blocked = has("REJECT") || has("REJECT-DROP") || has("PASS");
            let scope = if blocked || chain.first().is_none_or(|x| x.is_empty()) {
                3
            } else if has("DIRECT") {
                2
            } else {
                1
            };
            let node = chain.into_iter().next().unwrap_or_else(|| "—".into());
            let old = self.previous.get(&r.id);
            let counter = Flow {
                down: r.download,
                up: r.upload,
            };
            let flow = match old {
                Some((prev, _)) => counter.delta(*prev),
                None if sec.is_some() => counter,
                _ => Flow::default(),
            };
            let rate = sec
                .filter(|x| *x < 5.)
                .map(|s| flow.rate(s))
                .unwrap_or_default();
            let mut app = if meta.process.is_empty() {
                &meta.process_path
            } else {
                &meta.process
            }
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or("")
            .to_owned();
            if app.is_empty() {
                app = old
                    .map(|x| &x.1)
                    .filter(|v| *v != UNKNOWN)
                    .cloned()
                    .or_else(|| {
                        if (!retry && old.is_some())
                            || port(&meta.source_port) == 0
                            || meta.source.as_deref()?.parse::<std::net::IpAddr>().is_err()
                            || !(meta.network.eq_ignore_ascii_case("tcp")
                                || meta.network.eq_ignore_ascii_case("udp"))
                        {
                            return None;
                        }
                        owners
                            .get_or_insert_with(crate::platform::owners)
                            .lookup(&meta)
                    })
                    .unwrap_or_else(|| UNKNOWN.into());
            }
            next.insert(r.id.clone(), (counter, app.clone()));
            let ip = meta.ip.unwrap_or_default();
            let host = [meta.host, meta.sniff_host, ip.clone()]
                .into_iter()
                .find(|v| !v.is_empty())
                .unwrap_or_else(|| "未知目标".into())
                .trim_end_matches('.')
                .to_ascii_lowercase();
            if scope < 3 {
                data.totals[scope] += flow;
            }
            data.rows.push(Row {
                id: r.id,
                scope,
                app,
                host,
                node,
                ip,
                port: port(&meta.destination_port),
                net: meta.network,
                rule: r.rule,
                start: chrono::DateTime::parse_from_rfc3339(&r.start)
                    .map(|v| v.timestamp())
                    .unwrap_or_default(),
                seen: 0,
                counter,
                flow,
                rate,
            });
        }
        self.previous = next;
        if let Some(elapsed) = sec.filter(|x| *x < 5.) {
            for i in 1..3 {
                data.rates[i] = Some(data.totals[i].rate(elapsed));
            }
        }
        data.rows
            .sort_by_key(|r| std::cmp::Reverse((r.rate.total(), r.counter.total())));
    }
}

#[derive(Clone, Default)]
pub struct Sub {
    pub uid: String,
    pub name: String,
    pub active: bool,
    pub used: u64,
    pub total: u64,
    pub updated: i64,
    pub expire: i64,
}
impl Sub {
    pub fn left(&self) -> Option<u64> {
        (self.total > 0).then(|| self.total.saturating_sub(self.used))
    }
}
pub fn alert_keyset(
    cfg: &Config,
    day: NaiveDate,
    daily: u64,
    month: u64,
    apps: &[(String, Flow)],
    subs: &[Sub],
) -> Vec<(String, String)> {
    let mut hits = Vec::new();
    let mut test = |i: usize, v: f64, key: String, body: String| {
        if cfg.alerts[i] && v >= cfg.limits[i] {
            hits.push((format!("{i}/{key}"), body))
        }
    };
    const GB: f64 = 1073741824.;
    test(
        0,
        daily as f64 / GB,
        day.to_string(),
        format!("今日代理流量已达 {}", bytes(daily)),
    );
    test(
        1,
        month as f64 / GB,
        day.format("%Y-%m").to_string(),
        format!("本月代理流量已达 {}", bytes(month)),
    );
    for (name, f) in apps {
        test(
            2,
            f.total() as f64 / GB,
            format!("{day}/{name}"),
            format!("{name} 今日已用 {}", bytes(f.total())),
        );
    }
    for sub in subs {
        if cfg.alerts[3]
            && let Some(left) = sub.left()
            && left as f64 * 100. / sub.total as f64 <= cfg.limits[3]
        {
            hits.push((
                format!("3/{}/{}", sub.uid, sub.expire),
                format!("{} 套餐剩余 {}", sub.name, bytes(left)),
            ));
        }
        let remain = sub.expire - now();
        if cfg.alerts[4] && remain > 0 && remain as f64 <= cfg.limits[4] * 86400. {
            hits.push((
                format!("4/{}/{}", sub.uid, sub.expire),
                format!("{} 即将到期", sub.name),
            ));
        }
    }
    hits
}

pub struct Owners {
    pub map: HashMap<(bool, std::net::IpAddr, u16), HashSet<u32>>,
    pub names: HashMap<u32, String>,
    pub addresses: HashSet<std::net::IpAddr>,
}
impl Owners {
    pub fn lookup(&self, m: &Metadata) -> Option<String> {
        let addr = m.source.as_ref()?.parse::<std::net::IpAddr>().ok()?;
        let udp = m.network.eq_ignore_ascii_case("udp");
        if !udp && !m.network.eq_ignore_ascii_case("tcp") {
            return None;
        }
        let p = port(&m.source_port);
        let ids = self.map.get(&(udp, addr, p)).or_else(|| {
            if !udp || !(addr.is_loopback() || self.addresses.contains(&addr)) {
                return None;
            }
            let any = if addr.is_ipv4() {
                std::net::Ipv4Addr::UNSPECIFIED.into()
            } else {
                std::net::Ipv6Addr::UNSPECIFIED.into()
            };
            self.map.get(&(udp, any, p))
        })?;
        if ids.len() != 1 {
            return None;
        }
        self.names.get(ids.iter().next()?).cloned()
    }
}
