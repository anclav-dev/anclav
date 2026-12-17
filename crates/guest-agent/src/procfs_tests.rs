use super::*;

const STAT_SLEEP: &str = "812 (sleep) S 790 812 790 0 -1 4194304 92 0 0 0 3 2 0 0 20 0 1 0 4500 2240512 132 \
     18446744073709551615 1 1 0 0 0 0 0 0 0 0 0 0 17 1 0 0 0 0 0";
const STAT_ODD_NAME: &str = "900 (a) b (c)) R 1 900 900 0 -1 4194560 0 0 0 0 150 50 0 0 20 0 3 0 100 1 7 0 \
     18446744073709551615 1 1 0 0 0 0 0 0 0 0 0 0 17 1 0 0 0 0 0";
const STAT_KTHREAD: &str = "2 (kthreadd) S 0 0 0 0 -1 2129984 0 0 0 0 0 0 0 0 20 0 1 0 1 0 0 \
     18446744073709551615 0 0 0 0 0 0 0 2147483647 0 0 0 0 17 0 0 0 0 0 0";
const PROC_STAT: &str = "cpu  100 0 50 800 50 0 0 0 0 0\ncpu0 50 0 25 400 25 0 0 0 0 0\n\
     cpu1 50 0 25 400 25 0 0 0 0 0\nintr 1 2 3\nctxt 4\n";
const MEMINFO: &str =
    "MemTotal:        2014520 kB\nMemFree:          100000 kB\nMemAvailable:    1500000 kB\n";

#[test]
fn a_stat_line_gives_its_name_times_start_and_memory() {
    let s = parse_stat(STAT_SLEEP).unwrap();
    assert_eq!(
        s,
        Stat {
            comm: "sleep".into(),
            parent: 790,
            flags: 4_194_304,
            ticks: 5,
            threads: 1,
            started: 4500,
            rss_pages: 132,
        }
    );
    let odd = parse_stat(STAT_ODD_NAME).unwrap();
    assert_eq!(
        (odd.comm.as_str(), odd.ticks, odd.threads, odd.rss_pages),
        ("a) b (c)", 200, 3, 7)
    );
    assert!(parse_stat("12 (cut").is_none());
    assert!(parse_stat(STAT_KTHREAD).unwrap().flags & KERNEL_THREAD != 0);
}

#[test]
fn a_process_is_found_by_its_parent() {
    let proc = tempfile::tempdir().unwrap();
    for (pid, line) in [("812", STAT_SLEEP), ("900", STAT_ODD_NAME), ("2", STAT_KTHREAD)] {
        std::fs::create_dir(proc.path().join(pid)).unwrap();
        std::fs::write(proc.path().join(pid).join("stat"), line).unwrap();
    }
    std::fs::create_dir(proc.path().join("self")).unwrap();
    assert_eq!(children_of(proc.path(), 790), [812]);
    assert_eq!(children_of(proc.path(), 1), [900]);
    assert!(children_of(proc.path(), 4242).is_empty());
}

#[test]
fn the_machines_cpu_memory_and_uptime_read() {
    assert_eq!(
        parse_cpu(PROC_STAT).unwrap(),
        Cpu {
            total: 1000,
            idle: 850,
            cores: 2
        }
    );
    assert_eq!(
        parse_meminfo(MEMINFO).unwrap(),
        (2_014_520 * 1024, 1_500_000 * 1024)
    );
    assert_eq!(parse_uptime("1234.56 2000.00\n"), Some(123_456));
    assert_eq!(parse_uptime("junk"), None);
    let users = parse_passwd("root:x:0:0:root:/root:/bin/bash\ndev:x:1000:1000::/home/dev:/bin/bash\nbad\n");
    assert_eq!(users.get(&1000).map(String::as_str), Some("dev"));
    assert_eq!(users.len(), 2);
}

#[test]
fn a_cut_name_is_completed_from_the_program_and_the_arguments_are_one_line() {
    let line = b"/usr/bin/sleep\x00300\x00";
    assert_eq!(naming("sleep", line), ("sleep".into(), "300".into()));
    let long = b"/opt/tool/node-language-server\x00--stdio\x00a\nb\x00";
    assert_eq!(
        naming("node-language-s", long),
        ("node-language-server".into(), "--stdio a b".into())
    );
    assert_eq!(
        naming("Isolated Web Co", b"/opt/b/firefox\x00-content\x00").0,
        "Isolated Web Co"
    );
    assert_eq!(naming("kworker", b""), ("kworker".into(), String::new()));
}

fn proc(pid: u32, ticks: u64, started: u64, uid: u32, agent: bool) -> Proc {
    Proc {
        pid,
        stat: Stat {
            comm: format!("p{pid}"),
            parent: 1,
            flags: 0,
            ticks,
            threads: 2,
            started,
            rss_pages: 10,
        },
        known: Known {
            name: format!("p{pid}"),
            args: String::new(),
            uid,
            agent,
        },
    }
}

#[test]
fn a_sample_counts_each_process_and_the_machine_since_the_reading_before() {
    let units = Units {
        page_bytes: 4096,
        ticks_per_second: 100,
        users: HashMap::from([(0, "root".into()), (1000, "dev".into())]),
        own_pid: 300,
    };
    let before = Reading {
        uptime: 10_000,
        cpu: Cpu {
            total: 1000,
            idle: 800,
            cores: 2,
        },
        memory_total: 1000,
        memory_available: 600,
        procs: vec![proc(1, 50, 0, 0, false), proc(500, 100, 2000, 1000, false)],
    };
    let now = Reading {
        uptime: 10_100,
        cpu: Cpu {
            total: 1200,
            idle: 900,
            cores: 2,
        },
        procs: vec![
            proc(1, 50, 0, 0, false),
            proc(500, 150, 2000, 1000, false),
            proc(300, 0, 900, 0, false),
            proc(301, 0, 950, 0, true),
            proc(77, 20, 9000, 33, false),
        ],
        ..before.clone()
    };
    let s = sample(&before, &now, &units);
    assert_eq!(
        (s.cpu, s.cores, s.memory_used, s.memory_total),
        (1000, 2, 400, 1000)
    );
    let pids: Vec<u32> = s.processes.iter().map(|p| p.pid).collect();
    assert_eq!(pids, [1, 77, 300, 301, 500], "by pid");
    let by = |pid| s.processes.iter().find(|p| p.pid == pid).unwrap();
    assert_eq!((by(500).cpu, by(500).memory, by(500).up), (500, 40_960, 81));
    assert_eq!(by(500).user, "dev");
    assert_eq!(
        (by(500).more.cpu_time, by(500).more.threads),
        (Some(1500), Some(2))
    );
    assert!(
        s.reads.times && s.reads.details.is_empty(),
        "only the cheap numbers come by themselves"
    );
    assert_eq!(by(77).cpu, 0, "new since: no time to count from");
    assert_eq!(by(77).user, "33", "no name: its uid");
    let kinds: Vec<ProcessKind> = [1, 300, 301, 500, 77].map(|p| by(p).kind).into();
    assert_eq!(
        kinds,
        [
            ProcessKind::Protected,
            ProcessKind::Protected,
            ProcessKind::Protected,
            ProcessKind::User,
            ProcessKind::System
        ]
    );
}

#[test]
fn a_tree_like_proc_reads_without_the_kernels_threads() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let write = |p: &str, text: &[u8]| {
        let path = root.join(p);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write("stat", PROC_STAT.as_bytes());
    write("meminfo", MEMINFO.as_bytes());
    write("uptime", b"50.00 90.00\n");
    write("812/stat", STAT_SLEEP.as_bytes());
    write("812/cmdline", b"sleep\x00300\x00");
    write("2/stat", STAT_KTHREAD.as_bytes());
    write("self/stat", b"not a pid");
    let mut reader = ProcReader::new(root, None);
    let reading = reader.read().unwrap();
    assert_eq!(reading.uptime, 5000);
    assert_eq!(reading.procs.len(), 1, "{:?}", reading.procs);
    assert_eq!(reading.procs[0].known.args, "300");
    std::fs::write(root.join("812/cmdline"), b"sleep\x00999\x00").unwrap();
    assert_eq!(reader.read().unwrap().procs[0].known.args, "300", "named once");
}
