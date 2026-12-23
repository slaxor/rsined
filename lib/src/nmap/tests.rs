use super::*;

/// `nmap --system-dns -T4 -A -p 22,80,445,9999 10.20.0.10`, shortened.
const HARE: &str = include_str!("hare.xml");

fn events(xml: &str) -> Vec<Event> {
    Parser::default().feed(xml.as_bytes()).expect("well-formed")
}

/// The host in a scan that reports just one.
fn only_host(xml: &str) -> Found {
    let mut found = events(xml).into_iter().filter_map(|event| match event {
        Event::Found(found) => Some(*found),
        _ => None,
    });
    let host = found.next().expect("a host");
    assert_eq!(found.next(), None, "one host only");
    host
}

#[test]
fn events_come_in_order() {
    let kinds: Vec<String> = events(HARE)
        .iter()
        .map(|event| match event {
            Event::Progress { task, percent } => format!("{task} {percent}"),
            Event::Found(found) => found.addr.to_string(),
            Event::Finished { time, .. } => time.clone(),
        })
        .collect();
    let want = [
        "SYN Stealth Scan 45",
        "10.20.0.10",
        "Wed Dec 23 04:00:55 2026",
    ];
    assert_eq!(kinds, want);
}

#[test]
fn a_host_scanned_with_everything() {
    let Found {
        addr,
        state,
        host,
        covered,
    } = only_host(HARE);
    assert_eq!(
        (addr.to_string().as_str(), state.as_str()),
        ("10.20.0.10", "up")
    );
    assert_eq!(host.names, ["hare.lab"]);
    assert_eq!(
        host.device.as_deref(),
        Some("general purpose"),
        "the best guess"
    );
    assert_eq!(
        (host.os[0].name.as_str(), host.os[0].accuracy),
        ("Linux 5.3 - 5.4", 97)
    );

    let ports: Vec<_> = host
        .ports
        .iter()
        .map(|p| {
            (
                p.number,
                p.state.as_str(),
                p.service.as_str(),
                p.version.as_str(),
            )
        })
        .collect();
    let want = [
        (22, "open", "ssh", "OpenSSH 9.6p1 Debian 4 protocol 2.0"),
        (80, "open", "http", "Gitea"),
        (445, "closed", "microsoft-ds", ""),
        (9999, "closed", "abyss", ""),
    ];
    assert_eq!(ports, want);
    let strings = host.ports[1].scripts.last().expect("scripts of the port");
    assert_eq!(strings.id, "fingerprint-strings");
    assert_eq!(strings.output, "\n  GetRequest: \n    HTTP/1.1 200 OK");

    let route: Vec<_> = host
        .route
        .iter()
        .map(|hop| (hop.addr.to_string(), hop.name.as_deref()))
        .collect();
    let want = [
        ("192.168.178.1".into(), Some("fritz.box")),
        ("10.20.0.10".into(), Some("hare.lab")),
    ];
    assert_eq!(route, want);
    let tcp = |port| ("tcp".to_owned(), port..=port);
    assert_eq!(covered, [22, 80, 445, 9999].map(tcp));
}

#[test]
fn what_single_elements_mean() {
    type Get = fn(&Found) -> String;
    let cases: [(&str, &str, Get, &str); 6] = [
        (
            "hardware address",
            r#"<address addr="00:80:77:AA:BB:02" addrtype="mac" vendor="Brother"/>"#,
            |f| {
                let mac = f.host.mac.clone().unwrap_or_default();
                format!("{} {} {}", f.addr, mac.addr, mac.vendor)
            },
            "10.0.0.1 00:80:77:AA:BB:02 Brother",
        ),
        (
            "the same name twice",
            r#"<hostname name="a" type="user"/><hostname name="a" type="PTR"/>"#,
            |f| f.host.names.join(" "),
            "a",
        ),
        (
            "TLS",
            r#"<ports><port protocol="tcp" portid="443"><service name="http" tunnel="ssl"/></port></ports>"#,
            |f| f.host.ports[0].service.clone(),
            "ssl/http",
        ),
        (
            "a device told by its service",
            r#"<ports><port protocol="tcp" portid="80"><service name="http" devicetype="printer"/></port></ports>"#,
            |f| f.host.device.clone().unwrap_or_default(),
            "printer",
        ),
        (
            "a script about the host",
            r#"<ports><port protocol="tcp" portid="1"></port></ports><hostscript><script id="nbstat" output="NAS"/></hostscript>"#,
            |f| {
                format!(
                    "{} {}",
                    f.host.scripts[0].output,
                    f.host.ports[0].scripts.len()
                )
            },
            "NAS 0",
        ),
        ("no port scan", "", |f| f.covered.len().to_string(), "0"),
    ];
    for (name, xml, get, want) in cases {
        let xml = format!(
            r#"<nmaprun><scaninfo protocol="tcp" services="1-1000"/>
            <host><status state="up"/><address addr="10.0.0.1" addrtype="ipv4"/>{xml}</host></nmaprun>"#
        );
        assert_eq!(get(&only_host(&xml)), want, "{name}");
    }
}

#[test]
fn the_pieces_it_comes_in_do_not_matter() {
    let whole = events(HARE);
    for size in [1, 7, 100, 4096] {
        let mut parser = Parser::default();
        let pieces = HARE.as_bytes().chunks(size);
        let events: Vec<Event> = pieces
            .flat_map(|piece| parser.feed(piece).expect("well-formed"))
            .collect();
        assert_eq!(events, whole, "{size} bytes at a time");
    }
}
