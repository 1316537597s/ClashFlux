use crate::{model::*, store::*};
use chrono::{Duration, NaiveDate};
use std::path::Path;
fn raw(id: &str, chain: &str, down: u64) -> Raw {
    Raw {
        id: id.into(),
        metadata: Metadata {
            process: "Browser.exe".into(),
            host: "WWW.Example.CO.UK".into(),
            ..Default::default()
        },
        chains: Some(vec![chain.into(), "Group".into()]),
        download: down,
        upload: down / 2,
        ..Default::default()
    }
}
fn example() -> FrameData {
    let mut track = Tracker::default();
    let mut data = FrameData::default();
    track.sample(vec![], &mut FrameData::default());
    track.sample(
        vec![raw("1", "node", 40), raw("2", "DIRECT", 60)],
        &mut data,
    );
    data.rates = [None, Some(data.totals[1]), Some(data.totals[2])];
    data
}
fn day() -> NaiveDate {
    "2026-12-21".parse().unwrap()
}
fn memory() -> Db {
    Db::open(Path::new(":memory:")).unwrap()
}
#[test]
fn baseline_deltas_direct_reject_reset() {
    let mut track = Tracker::default();
    let mut initial = FrameData::default();
    track.sample(vec![raw("x", "node", 10)], &mut initial);
    assert_eq!(initial.totals, [Flow::default(); 3]);
    let mut data = FrameData::default();
    track.sample(
        vec![
            raw("x", "node", 40),
            raw("x", "node", 80),
            raw("y", "DIRECT", 20),
            raw("z", "REJECT", 30),
            raw("q", "REJECT-DROP", 20),
        ],
        &mut data,
    );
    assert_eq!(data.totals[1], Flow { down: 30, up: 15 });
    assert_eq!(data.totals[2], Flow { down: 20, up: 10 });
    let mut reset = FrameData::default();
    track.sample(vec![raw("x", "node", 1)], &mut reset);
    assert_eq!(reset.totals[1].total(), 0);
    track.reset_clash();
    let mut after = FrameData::default();
    track.sample(vec![raw("x", "node", 900)], &mut after);
    assert_eq!(after.totals[1].total(), 0);
}
#[test]
fn adapter_change_cannot_create_traffic() {
    let mut tr = Tracker::default();
    let mut f = FrameData::default();
    for (name, v) in [("a", 10), ("b", 100)] {
        tr.adapter(name, Flow { up: 0, down: v }, &mut f);
        assert_eq!(f.totals[0].total(), 0);
    }
    tr.adapter("b", Flow { up: 1, down: 104 }, &mut f);
    assert_eq!(f.totals[0].total(), 5);
}
#[test]
fn ip_and_public_suffix() {
    assert_eq!(root_domain("a.b.example.co.uk"), "example.co.uk");
    assert_eq!(root_domain("192.0.2.1"), "192.0.2.1");
    assert_eq!(root_domain("::1"), "::1");
    let key = (true, "127.0.0.1".parse().unwrap(), 3366);
    let mut owners = Owners {
        map: Default::default(),
        names: Default::default(),
        addresses: Default::default(),
    };
    let m = Metadata {
        network: "udp".into(),
        source: Some("127.0.0.1".into()),
        source_port: serde_json::json!("3366"),
        ..Default::default()
    };
    owners.map.entry(key).or_default().insert(18);
    owners.names.insert(18, "app".into());
    assert_eq!(owners.lookup(&m).as_deref(), Some("app"));
    owners.map.get_mut(&key).unwrap().insert(21);
    assert_eq!(owners.lookup(&m), None);
}
#[test]
fn persistence_and_independent_retention() {
    let path = std::env::temp_dir().join(format!(
        "clashflux-test-{}-{}.sqlite",
        std::process::id(),
        chrono::Local::now().timestamp_micros()
    ));
    assert!(!path.exists());
    let mut db = Db::open(&path).unwrap();
    let mut cfg = Config::default();
    let d = day();
    db.save(&cfg, None, d).unwrap();
    db.record(&example(), d, 1000, &cfg, true).unwrap();
    db.record(&example(), d, 1001, &cfg, false).unwrap();
    assert_eq!(db.counts().unwrap(), [2, 2, 2, 1, 2, 0]);
    assert_eq!(db.trend(1, 0).unwrap()[0].1.total(), 60);
    assert_eq!(
        db.usage(1, 1, d, d, "Browser.exe").unwrap()[0].0,
        "www.example.co.uk"
    );
    assert_eq!(
        db.usage(1, 2, d, d, "www.example.co.uk").unwrap()[0].0,
        "Browser.exe"
    );
    assert_eq!(db.usage(1, 3, d, d, "").unwrap()[0].0, "node");
    assert_eq!(db.usage(2, 0, d, d, "").unwrap()[0].1.total(), 180);
    drop(db);
    let mut db = Db::open(&path).unwrap();
    assert_eq!(db.load().unwrap().days, cfg.days);
    cfg.days[2] = 1;
    cfg.days[5] = 7;
    db.save(&cfg, None, d + Duration::days(1)).unwrap();
    assert_eq!(db.counts().unwrap(), [2, 2, 0, 1, 2, 0]);
    assert!(db.usage(1, 1, d, d, "Browser.exe").unwrap().is_empty());
    db.record(&example(), d + Duration::days(1), 90000, &cfg, true)
        .unwrap();
    let raw = db.history(1, d, d + Duration::days(1)).unwrap();
    assert_eq!(raw.len(), 1);
    assert_eq!(raw[0].counter.total(), 60);
    db.clear(2).unwrap();
    assert_eq!(db.counts().unwrap(), [4, 4, 0, 2, 4, 2]);
    cfg.days = [0; 6];
    db.save(&cfg, None, d).unwrap();
    db.record(&example(), d, 1000, &cfg, false).unwrap();
    assert_eq!(db.counts().unwrap(), [0; 6]);
    drop(db);
    std::fs::remove_file(path).unwrap();
}
#[test]
fn simultaneous_history_rows_have_distinct_ids() {
    let mut db = memory();
    let mut cfg = Config::default();
    cfg.days[5] = 7;
    let mut data = example();
    for row in &mut data.rows {
        row.scope = 1;
    }
    db.record(&data, day(), 123, &cfg, false).unwrap();
    let history = db.history(1, day(), day()).unwrap();
    assert_eq!(history.len(), 2);
    assert_eq!(history[0].seen, history[1].seen);
    assert_ne!(history[0].id, history[1].id);
}
#[test]
fn calendar_and_retention() {
    let d = day();
    assert_eq!(starts(d)[1], d);
    assert_eq!(starts(d + Duration::days(6))[1], d);
    let list = vec![
        ("2026-11-30".into(), Flow { down: 7, up: 3 }),
        ("2026-12-20".into(), Flow { down: 10, up: 5 }),
        ("2026-12-21".into(), Flow { down: 30, up: 20 }),
    ];
    assert_eq!(
        periods(&list, d).map(|f| f.unwrap().total()),
        [50, 50, 65, 75]
    );
    assert!(periods(&vec![], d).iter().all(Option::is_none));
    assert_eq!(cutoff(d, 7), "2026-12-15");
    let cfg = Config::default();
    let mut next = cfg.clone();
    next.days[3] = 30;
    next.days[4] = 90;
    assert_eq!(affected(d, &cfg, &next).len(), 1);
}
#[test]
fn alert_dedup_and_rearm() {
    let mut db = memory();
    let cfg = Config {
        alerts: [true; 5],
        ..Config::default()
    };
    let app = vec![(
        "Browser.exe".into(),
        Flow {
            up: 0,
            down: 1 << 30,
        },
    )];
    let subs = vec![Sub {
        uid: "u".into(),
        used: 96,
        total: 100,
        expire: now() + 3600,
        ..Default::default()
    }];
    let hits = alert_keyset(&cfg, day(), 6 << 30, 81 << 30, &app, &subs);
    assert_eq!(hits.len(), 5);
    assert_eq!(db.alerts(hits.clone()).unwrap().len(), 5);
    assert!(db.alerts(hits.clone()).unwrap().is_empty());
    db.alerts(vec![]).unwrap();
    assert_eq!(db.alerts(hits).unwrap().len(), 5);
}
#[cfg(windows)]
#[test]
fn local_config_encryption() {
    let mut db = memory();
    let cfg = Config {
        endpoint: "127.0.0.1:12345".into(),
        ..Default::default()
    };
    db.save(&cfg, Some("fixture"), day()).unwrap();
    let enc: Vec<u8> =
        db.0.query_row("SELECT key_blob FROM settings", [], |r| r.get(0))
            .unwrap();
    assert_ne!(&enc, b"fixture");
    assert_eq!(db.secret().unwrap(), "fixture");
    db.save(&cfg, None, day()).unwrap();
    assert_eq!(db.secret().unwrap(), "fixture");
    db.save(&cfg, Some(""), day()).unwrap();
    assert_eq!(db.secret().unwrap(), "");
}

#[test]
fn write_retry_is_atomic_and_not_counted_twice() {
    let mut db = memory();
    let mut pending = Pending::default();
    let cfg = Config::default();
    for t in [120, 121, 122, 123, 124] {
        pending.add(&example(), day(), t, &cfg, t == 120);
    }
    db.0.execute_batch("CREATE TEMP TRIGGER fail_minutes BEFORE INSERT ON minutes BEGIN SELECT RAISE(ABORT,'busy'); END;").unwrap();
    assert!(pending.flush(&mut db).is_err());
    assert_eq!(db.counts().unwrap(), [0; 6]);
    assert_eq!(pending.samples, 5);
    db.0.execute_batch("DROP TRIGGER fail_minutes").unwrap();
    pending.flush(&mut db).unwrap();
    pending.flush(&mut db).unwrap();
    assert_eq!(db.usage(1, 0, day(), day(), "").unwrap()[0].1.total(), 300);
    assert_eq!(db.usage(2, 0, day(), day(), "").unwrap()[0].1.total(), 450);
    assert_eq!(db.trend(1, 0).unwrap()[0].1.total(), 60);
    assert_eq!(pending.samples, 0);
}
#[test]
fn catch_up_bytes_do_not_become_a_speed_spike() {
    let mut db = memory();
    let mut sample = example();
    sample.rates[1] = None;
    let cfg = Config::default();
    db.record(&sample, day(), 120, &cfg, true).unwrap();
    assert!(db.trend(1, 0).unwrap().is_empty());
    sample.rates[1] = Some(Flow { down: 20, up: 10 });
    db.record(&sample, day(), 122, &cfg, false).unwrap();
    assert_eq!(db.usage(1, 0, day(), day(), "").unwrap()[0].1.total(), 120);
    assert_eq!(db.trend(1, 0).unwrap()[0].1.total(), 30);
}
#[test]
fn batch_keeps_days_scopes_and_minutes_separate() {
    let mut db = memory();
    let mut batch = Pending::default();
    let cfg = Config::default();
    let next = day() + Duration::days(1);
    batch.add(&example(), day(), 119, &cfg, true);
    batch.add(&example(), next, 120, &cfg, true);
    batch.flush(&mut db).unwrap();
    assert_eq!(db.usage(1, 0, day(), next, "").unwrap().len(), 2);
    assert_eq!(db.trend(1, 0).unwrap().len(), 2);
    assert_eq!(
        db.usage(1, 1, next, next, "Browser.exe").unwrap()[0]
            .1
            .total(),
        60
    );
}

#[test]
fn ranks_group_by_name_and_sort_ties_across_days() {
    let mut db = memory();
    let d = day();
    let mut data = example();
    for r in &mut data.rows {
        r.app = "Beta".into();
        r.scope = 1;
        r.flow = Flow { down: 32, up: 16 };
    }
    data.rows[1].app = "Alpha".into();
    let cfg = Config::default();
    db.record(&data, d, 1, &cfg, true).unwrap();
    db.record(&data, d + Duration::days(1), 86401, &cfg, true)
        .unwrap();
    let result = db.usage(1, 1, d, d + Duration::days(1), "").unwrap();
    assert_eq!(
        result,
        vec![
            ("Alpha".into(), Flow { down: 64, up: 32 }),
            ("Beta".into(), Flow { down: 64, up: 32 })
        ]
    );
    let reverse = db
        .usage(1, 2, d, d + Duration::days(1), "www.example.co.uk")
        .unwrap();
    assert_eq!(result, reverse);
    assert!(
        db.usage(2, 1, d, d + Duration::days(1), "")
            .unwrap()
            .is_empty()
    );
}

#[test]
fn newest_thousand_connections_keep_scope_day_and_tie_order() {
    let mut db = memory();
    let mut cfg = Config::default();
    cfg.days[5] = 7;
    let d = day();
    let data = FrameData {
        rows: (0..1050)
            .map(|i| Row {
                id: format!("{i:04}"),
                scope: 1,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    db.record(&data, d, 180, &cfg, true).unwrap();
    let next = d + Duration::days(1);
    db.record(&example(), next, 86420, &cfg, true).unwrap();
    let results = db.history(1, d, next).unwrap();
    assert_eq!(results.len(), 1000);
    assert_eq!(results[0].seen, 86420);
    assert!(results[1].id.ends_with("/0000"));
    assert!(results[999].id.ends_with("/0998"));
    assert_eq!(db.history(2, d, next).unwrap().len(), 1);
    assert!(db.history(1, d, d).unwrap().iter().all(|r| r.seen == 180));
}

#[test]
#[ignore = "Creates two temporary tables of one million rows each"]
fn million_rows() {
    use std::time::Instant;
    // SQLite's empty filename creates a private temporary database deleted on close.
    let db = Db::open(Path::new("")).unwrap();
    db.0.execute_batch(
        "
      CREATE TEMP TABLE seq(n INTEGER PRIMARY KEY);
      WITH RECURSIVE ids(n) AS (SELECT 0 UNION ALL SELECT n+1 FROM ids WHERE n<9999)
      INSERT INTO seq SELECT n FROM ids;
      BEGIN;
    ",
    )
    .unwrap();
    let d = day();
    for i in 0..100 {
        let date = (d - Duration::days(99 - i)).to_string();
        let start = i * 86400;
        db.0.execute("INSERT INTO history SELECT ?1,printf('%08x-%08x-%06d',?2,n,n),n%2+1,'app'||n%20,'s'||n||'.example.org','node','192.0.2.1',443,'tcp','Domain',?2+n,?2+n/10,n,2*n FROM seq",rusqlite::params![date,start]).unwrap();
        db.0.execute(
            "INSERT INTO usage SELECT 2,1,?1,printf('site%05d.example.net',n),'',n,2*n FROM seq",
            [date],
        )
        .unwrap();
    }
    db.0.execute_batch("COMMIT").unwrap();
    let from = d - Duration::days(99);
    let mut times = Vec::new();
    for _ in 0..3 {
        let t = Instant::now();
        let recent = db.history(1, from, d).unwrap();
        let h = t.elapsed();
        let t = Instant::now();
        let rank = db.usage(1, 2, from, d, "").unwrap();
        let all = t.elapsed();
        let past = db.totals(1, 2, from, d.pred_opt().unwrap(), "").unwrap();
        let t = Instant::now();
        let mut rolling = past.clone();
        for (k, v) in db.totals(1, 2, d, d, "").unwrap() {
            *rolling.entry(k).or_default() += v;
        }
        let refreshed = ranked(rolling);
        let live = t.elapsed();
        assert_eq!(rank, refreshed);
        assert_eq!(recent.len(), 1000);
        assert_eq!(
            recent.iter().map(|r| r.counter.total()).sum::<u64>(),
            26_997_000
        );
        assert_eq!(rank.len(), 10000);
        assert_eq!(
            rank.iter().map(|r| r.1.total()).sum::<u64>(),
            14_998_500_000
        );
        times.push((h, all, live));
    }
    eprintln!("latest 1000, initial ranking, live ranking: {times:?}");
}
