use crate::model::*;
use anyhow::Result;
use chrono::{Duration, NaiveDate};
use rusqlite::{Connection, OptionalExtension, params};
use std::path::Path;
pub type Ranking = Vec<(String, Flow)>;
pub struct Db(pub Connection);

pub fn cutoff(date: NaiveDate, n: i32) -> String {
    match n {
        -1 => String::new(),
        0 => "9999-12-31".into(),
        _ => (date - Duration::days(i64::from(n.clamp(1, 36500) - 1))).to_string(),
    }
}
pub fn affected(day: NaiveDate, old: &Config, new: &Config) -> Vec<String> {
    (0..6)
        .filter_map(|i| {
            let after = cutoff(day, new.days[i]);
            if after <= cutoff(day, old.days[i]) {
                return None;
            }
            let scope = if new.days[i] == 0 {
                "全部已有记录".into()
            } else {
                format!("{after} 之前")
            };
            Some(format!("{} · {scope}", DIMENSIONS[i]))
        })
        .collect()
}
fn read_flow(r: &rusqlite::Row<'_>) -> rusqlite::Result<Flow> {
    Ok(Flow {
        down: r.get::<_, i64>(1)? as u64,
        up: r.get::<_, i64>(2)? as u64,
    })
}
impl Db {
    pub fn open(path: &Path) -> Result<Self> {
        let c = Connection::open(path)?;
        c.busy_timeout(std::time::Duration::from_secs(3))?;
        c.execute_batch("
        PRAGMA journal_mode=WAL;
        PRAGMA synchronous=NORMAL;
        PRAGMA secure_delete=ON;
        CREATE TABLE IF NOT EXISTS settings(id INTEGER PRIMARY KEY,config TEXT NOT NULL,key_blob BLOB NOT NULL);
        CREATE TABLE IF NOT EXISTS usage(kind INTEGER,scope INTEGER,day TEXT,name TEXT,other TEXT,
          down INTEGER NOT NULL,up INTEGER NOT NULL,PRIMARY KEY(kind,scope,day,name,other)) WITHOUT ROWID;
        CREATE TABLE IF NOT EXISTS minutes(t INTEGER,scope INTEGER,day TEXT,down INTEGER,up INTEGER,samples INTEGER,PRIMARY KEY(t,scope)) WITHOUT ROWID;
        CREATE INDEX IF NOT EXISTS minute_day ON minutes(day);
        CREATE TABLE IF NOT EXISTS history(day TEXT,id TEXT,scope INTEGER,app TEXT,host TEXT,node TEXT,ip TEXT,port INTEGER,net TEXT,rule TEXT,started INTEGER,seen INTEGER,down INTEGER,up INTEGER,PRIMARY KEY(day,id)) WITHOUT ROWID;
        CREATE INDEX IF NOT EXISTS last_seen ON history(seen);
        CREATE TABLE IF NOT EXISTS notified(k TEXT PRIMARY KEY);
        ")?;
        Ok(Self(c))
    }
    pub fn load(&self) -> Result<Config> {
        let json = self
            .0
            .query_row("SELECT config FROM settings WHERE id=1", [], |r| {
                r.get::<_, String>(0)
            })
            .optional()?;
        Ok(match json {
            Some(v) => serde_json::from_str(&v)?,
            None => Config::default(),
        })
    }
    pub fn secret(&self) -> Result<String> {
        let blob = self
            .0
            .query_row("SELECT key_blob FROM settings WHERE id=1", [], |r| {
                r.get::<_, Vec<u8>>(0)
            })
            .optional()?
            .unwrap_or_default();
        Ok(String::from_utf8(crate::platform::protect(&blob, false)?)?)
    }
    pub fn save(&mut self, cfg: &Config, secret: Option<&str>, day: NaiveDate) -> Result<()> {
        let enc = secret
            .map(|s| crate::platform::protect(s.as_bytes(), true))
            .transpose()?;
        let tx = self.0.transaction()?;
        tx.execute("INSERT INTO settings VALUES (1,?1,COALESCE(?2,X'')) ON CONFLICT(id) DO UPDATE SET config=?1,key_blob=COALESCE(?2,key_blob)",
            params![serde_json::to_string(cfg)?,enc])?;
        Self::expire(&tx, cfg, day)?;
        tx.commit()?;
        Ok(())
    }
    fn remove(c: &Connection, i: usize, before: &str) -> Result<()> {
        match i {
            0..=3 => {
                c.execute(
                    "DELETE FROM usage WHERE kind=?1 AND day<?2",
                    params![i as i32, before],
                )?;
                if matches!(i, 1 | 2) {
                    c.execute("DELETE FROM usage WHERE kind=6 AND day<?1", [before])?;
                }
                if i == 1 {
                    c.execute(
                        "DELETE FROM notified WHERE k LIKE '2/%' AND substr(k,3,10)<?1",
                        [before],
                    )?;
                }
            }
            4 => {
                c.execute("DELETE FROM minutes WHERE day<?1", [before])?;
            }
            5 => {
                c.execute("DELETE FROM history WHERE day<?1", [before])?;
            }
            _ => anyhow::bail!("未知数据类型"),
        }
        Ok(())
    }
    fn expire(c: &Connection, cfg: &Config, day: NaiveDate) -> Result<()> {
        for (i, n) in cfg.days.iter().enumerate() {
            if *n != -1 {
                Self::remove(c, i, &cutoff(day, *n))?;
            }
        }
        Ok(())
    }
    pub fn clear(&mut self, i: usize) -> Result<()> {
        let tx = self.0.transaction()?;
        Self::remove(&tx, i, "9999-12-31")?;
        tx.commit()?;
        Ok(())
    }
    pub fn record(
        &mut self,
        data: &FrameData,
        day: NaiveDate,
        t: i64,
        cfg: &Config,
        maintenance: bool,
    ) -> Result<()> {
        let tx = self.0.transaction()?;
        if maintenance {
            Self::expire(&tx, cfg, day)?
        }
        let d = day.to_string();
        {
            let mut st = tx.prepare_cached(
                "INSERT INTO usage VALUES(?1,?2,?3,?4,?5,?6,?7)
                ON CONFLICT DO UPDATE SET down=down+excluded.down,up=up+excluded.up",
            )?;
            let mut add =
                |kind: usize, scope: usize, name: &str, other: &str, f: Flow| -> Result<()> {
                    if kind == 6 || cfg.days[kind] != 0 {
                        st.execute(params![
                            kind as i32,
                            scope as i32,
                            d,
                            name,
                            other,
                            i64::try_from(f.down)?,
                            i64::try_from(f.up)?
                        ])?;
                    }
                    Ok(())
                };
            for i in 0..3 {
                let f = data.totals[i];
                if data.rates[i].is_none() && f.total() == 0 {
                    continue;
                }
                add(0, i, "", "", f)?;
                if cfg.days[4] != 0 {
                    tx.execute("INSERT INTO minutes VALUES(?1,?2,?3,?4,?5,1)
                      ON CONFLICT DO UPDATE SET down=down+excluded.down,up=up+excluded.up,samples=samples+1",
                      params![t/60*60,i as i32,d,i64::try_from(f.down)?,i64::try_from(f.up)?])?;
                }
            }
            let mut hist=tx.prepare_cached("INSERT INTO history VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)
                ON CONFLICT DO UPDATE SET seen=excluded.seen,down=down+excluded.down,up=up+excluded.up")?;
            for r in &data.rows {
                if r.scope >= 3 {
                    continue;
                }
                let f = r.flow;
                if cfg.days[5] != 0 {
                    hist.execute(params![
                        d,
                        r.id,
                        r.scope as i32,
                        r.app,
                        r.host,
                        r.node,
                        r.ip,
                        r.port,
                        r.net,
                        r.rule,
                        r.start,
                        t,
                        i64::try_from(f.down)?,
                        i64::try_from(f.up)?
                    ])?;
                }
                if f.total() == 0 {
                    continue;
                }
                add(1, r.scope, &r.app, "", f)?;
                add(2, r.scope, &r.host, "", f)?;
                if r.scope == 1 {
                    add(3, r.scope, &r.node, "", f)?
                }
                if cfg.days[1] != 0 && cfg.days[2] != 0 {
                    add(6, r.scope, &r.app, &r.host, f)?
                }
            }
        }
        tx.commit()?;
        Ok(())
    }
    pub fn counts(&self) -> Result<[u64; 6]> {
        let mut out = [0; 6];
        for (i, n) in out.iter_mut().enumerate().take(4) {
            *n = self.0.query_row(
                "SELECT count(*) FROM usage WHERE kind=?1",
                [i as i32],
                |r| r.get::<_, i64>(0),
            )? as u64;
        }
        out[4] = self
            .0
            .query_row("SELECT count(*) FROM minutes", [], |r| r.get::<_, i64>(0))?
            as u64;
        out[5] = self
            .0
            .query_row("SELECT count(*) FROM history", [], |r| r.get::<_, i64>(0))?
            as u64;
        Ok(out)
    }
    pub fn usage(
        &self,
        scope: usize,
        kind: usize,
        from: NaiveDate,
        to: NaiveDate,
        relation: &str,
    ) -> Result<Ranking> {
        let (field, filter) = match (kind, relation.is_empty()) {
            (0, _) => ("day", ""),
            (_, true) => ("name", ""),
            (1, false) => ("other", "AND name=?5"),
            _ => ("name", "AND other=?5"),
        };
        let sql = format!(
            "SELECT {field},sum(down),sum(up) FROM usage WHERE kind=?1 AND scope=?2 AND day BETWEEN ?3 AND ?4 {filter} GROUP BY {field} ORDER BY {}",
            if kind == 0 {
                "day DESC"
            } else {
                "sum(down)+sum(up) DESC,name"
            }
        );
        let mut st = self.0.prepare_cached(&sql)?;
        let mut p = vec![
            kind.to_string(),
            scope.to_string(),
            from.to_string(),
            to.to_string(),
        ];
        if !relation.is_empty() {
            p[0] = "6".to_owned();
            p.push(relation.into());
        }
        let rows = st.query_map(rusqlite::params_from_iter(&p), |r| {
            Ok((r.get(0)?, read_flow(r)?))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
    pub fn history(&self, scope: usize, from: NaiveDate, to: NaiveDate) -> Result<Vec<Row>> {
        let mut st = self.0.prepare_cached(
            "SELECT app,down,up,host,node,ip,port,net,rule,started,seen,day || '/' || id
            FROM history WHERE scope=?1 AND day BETWEEN ?2 AND ?3 ORDER BY seen DESC,id LIMIT 1000",
        )?;
        Ok(st
            .query_map(
                params![scope as i32, from.to_string(), to.to_string()],
                |r| {
                    Ok(Row {
                        app: r.get(0)?,
                        counter: read_flow(r)?,
                        host: r.get(3)?,
                        node: r.get(4)?,
                        ip: r.get(5)?,
                        port: r.get(6)?,
                        net: r.get(7)?,
                        rule: r.get(8)?,
                        start: r.get(9)?,
                        seen: r.get(10)?,
                        id: r.get(11)?,
                        scope,
                        ..Default::default()
                    })
                },
            )?
            .collect::<rusqlite::Result<_>>()?)
    }
    pub fn trend(&self, scope: usize, after: i64) -> Result<Vec<(i64, Flow)>> {
        let mut st = self.0.prepare_cached(
            "SELECT t,down/samples,up/samples FROM minutes WHERE scope=?1 AND t>=?2 ORDER BY t",
        )?;
        Ok(st
            .query_map(params![scope as i32, after], |r| {
                Ok((r.get(0)?, read_flow(r)?))
            })?
            .collect::<rusqlite::Result<_>>()?)
    }
    pub fn alerts(&mut self, hits: Vec<(String, String)>) -> Result<Vec<String>> {
        let tx = self.0.transaction()?;
        let mut send = Vec::new();
        let mut recorded = tx
            .prepare("SELECT k FROM notified")?
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<std::collections::HashSet<_>>>()?;
        for (k, msg) in hits {
            if !recorded.remove(&k) {
                tx.execute("INSERT OR IGNORE INTO notified VALUES (?1)", [k])?;
                send.push(msg);
            }
        }
        for k in recorded {
            tx.execute("DELETE FROM notified WHERE k=?1", [k])?;
        }
        tx.commit()?;
        Ok(send)
    }
}
pub fn periods(days: &Ranking, today: NaiveDate) -> [Option<Flow>; 4] {
    let mut out = [None; 4];
    for (i, start) in starts(today).iter().enumerate() {
        let key = start.to_string();
        for (day, f) in days {
            if day >= &key {
                *out[i].get_or_insert(Flow::default()) += *f;
            }
        }
    }
    out
}
