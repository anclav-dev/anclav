use super::*;

fn tcp(port: u16, flags: u8) -> Headers {
    Headers {
        proto: TCP,
        src: Ipv4Addr::new(10, 0, 2, 15),
        dst: Ipv4Addr::new(1, 1, 1, 1),
        ports: Some((port, 443)),
        tcp_flags: flags,
        icmp_type: None,
        fragment: false,
        header_len: 20,
        total_len: 60,
    }
}

fn reply(h: &Headers, flags: u8) -> Headers {
    let (s, d) = h.ports.unwrap();
    Headers {
        src: h.dst,
        dst: h.src,
        ports: Some((d, s)),
        tcp_flags: flags,
        ..*h
    }
}

fn log() -> (tempfile::TempDir, ConnLog) {
    let d = tempfile::tempdir().unwrap();
    let l = ConnLog::open(&d.path().join("net.log")).unwrap();
    (d, l)
}

fn lines(d: &tempfile::TempDir, l: ConnLog) -> String {
    drop(l);
    std::fs::read_to_string(d.path().join("net.log")).unwrap()
}

#[test]
fn a_fin_counts_once_per_direction_and_both_close_the_flow() {
    let (d, l) = log();
    let now = Instant::now();
    let mut f = Flows::new(now);
    let h = tcp(5000, 0);
    f.outbound(&h, now, &l, "wg");
    f.outbound(&tcp(5000, TCP_FIN), now, &l, "wg");
    f.outbound(&tcp(5000, TCP_FIN), now, &l, "wg");
    f.sweep(now, &l);
    assert_eq!(f.len(), 1, "a retransmitted FIN is not the other side's");
    f.inbound(&reply(&h, TCP_FIN), now);
    f.sweep(now, &l);
    assert_eq!(f.len(), 0);
    assert!(lines(&d, l).contains(r#""event":"close""#));
}

#[test]
fn many_new_flows_to_one_place_are_counted_not_listed() {
    let (d, l) = log();
    let now = Instant::now();
    let mut f = Flows::new(now);
    for port in 0..50 {
        f.outbound(&tcp(1000 + port, 0), now, &l, "wg");
    }
    f.sweep(now + WINDOW, &l);
    let text = lines(&d, l);
    assert_eq!(text.matches(r#""event":"connect""#).count(), 20);
    assert!(text.contains(r#""count":30"#), "{text}");
}

#[test]
fn many_new_flows_everywhere_are_capped_as_a_whole() {
    let (d, l) = log();
    let now = Instant::now();
    let mut f = Flows::new(now);
    for i in 0..500u16 {
        let mut h = tcp(2000 + i, 0);
        let [hi, lo] = i.to_be_bytes();
        h.dst = Ipv4Addr::new(203, 0, hi, lo);
        f.outbound(&h, now, &l, "wg");
    }
    f.sweep(now + WINDOW, &l);
    let text = lines(&d, l);
    assert_eq!(text.matches(r#""event":"connect""#).count(), 200);
    assert!(
        text.contains("too many at once") && text.contains(r#""count":300"#),
        "{text}"
    );
}

#[test]
fn quiet_flows_close_from_the_front_and_the_table_stays_bounded() {
    let (_d, l) = log();
    let now = Instant::now();
    let mut f = Flows::new(now);
    let mut udp = tcp(7000, 0);
    udp.proto = UDP;
    f.outbound(&udp, now, &l, "wg");
    f.sweep(now + UDP_IDLE * 2, &l);
    assert_eq!(f.len(), 0);
    for port in 0..u16::try_from(MAX_FLOWS + 10).unwrap() {
        f.outbound(&tcp(port, 0), now, &l, "wg");
    }
    assert_eq!(f.len(), MAX_FLOWS);
}
