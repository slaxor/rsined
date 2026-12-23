use super::*;

const SEEN: IpAddr = IpAddr::V4(std::net::Ipv4Addr::new(10, 0, 0, 1));
const OTHER: IpAddr = IpAddr::V4(std::net::Ipv4Addr::new(10, 0, 0, 2));
const OUTSIDE: IpAddr = IpAddr::V4(std::net::Ipv4Addr::new(10, 0, 1, 1));

fn net(text: &str) -> IpNet {
    text.parse().expect("a network")
}

fn port(number: u16, state: &str, version: &str) -> Port {
    Port {
        number,
        protocol: "tcp".into(),
        state: state.into(),
        version: version.into(),
        ..Port::default()
    }
}

fn found(state: &str, ports: &[Port], covered: RangeInclusive<u16>) -> Found {
    Found {
        addr: SEEN,
        state: state.into(),
        host: Host {
            ports: ports.to_vec(),
            ..Host::default()
        },
        covered: vec![("tcp".into(), covered)],
    }
}

/// A port's number, state and version.
type Brief<'a> = (u16, &'a str, &'a str);

fn ports(page: &Page) -> Vec<Brief<'_>> {
    page.hosts[&SEEN]
        .ports
        .iter()
        .map(|p| (p.number, p.state.as_str(), p.version.as_str()))
        .collect()
}

#[test]
fn a_later_scan_updates_what_it_covers() {
    let first = [port(22, "open", "OpenSSH"), port(8080, "open", "nginx")];
    type Case<'a> = (&'a str, &'a [Port], RangeInclusive<u16>, &'a [Brief<'a>]);
    let cases: [Case; 4] = [
        (
            "a sweep that looks at no ports",
            &[],
            0..=0,
            &[(22, "open", "OpenSSH"), (8080, "open", "nginx")],
        ),
        (
            "a port gone, another out of range",
            &[],
            1..=1000,
            &[(8080, "open", "nginx")],
        ),
        (
            "no version this time",
            &[port(22, "open", "")],
            1..=1000,
            &[(22, "open", "OpenSSH"), (8080, "open", "nginx")],
        ),
        (
            "filtered now, and one more",
            &[port(22, "filtered", ""), port(80, "open", "Apache")],
            1..=1000,
            &[
                (22, "filtered", ""),
                (80, "open", "Apache"),
                (8080, "open", "nginx"),
            ],
        ),
    ];
    for (name, second, covered, want) in cases {
        let mut page = Page::default();
        page.found(found("up", &first, 1..=65535));
        page.found(found("up", second, covered));
        assert_eq!(ports(&page), want, "{name}");
    }
}

#[test]
fn only_hosts_that_answer_are_added() {
    let cases = [("up", 1), ("down", 0), ("unknown", 0)];
    for (state, hosts) in cases {
        let mut page = Page::default();
        page.found(found(state, &[], 0..=0));
        assert_eq!(page.hosts.len(), hosts, "{state}");
    }
}

#[test]
fn what_the_user_did_survives_a_scan() {
    let mut page = Page::default();
    page.found(found("up", &[], 0..=0));
    let at = Point { x: 5, y: 7 };
    page.set_label(&Node::Host(SEEN), " router ");
    page.place(&Node::Host(SEEN), Some(at));
    page.found(found("up", &[port(22, "open", "")], 1..=1000));
    let host = &page.hosts[&SEEN];
    assert_eq!((host.name(), host.at), (Some("router"), Some(at)));
}

#[test]
fn routers_on_the_way_are_added() {
    let mut page = Page::default();
    let hop = |addr, name: Option<&str>| Hop {
        addr,
        name: name.map(Into::into),
    };
    let mut report = found("up", &[], 0..=0);
    report.host.route = vec![hop(OUTSIDE, Some("gw")), hop(SEEN, None)];
    page.found(report);
    assert_eq!(page.hosts[&OUTSIDE].name(), Some("gw"));
    assert!(page.routes(OUTSIDE), "it is on the way");
    assert!(!page.routes(SEEN), "it is where the route ends");
}

#[test]
fn hosts_a_scan_should_have_seen_are_down() {
    let everyone = [SEEN, OTHER, OUTSIDE];
    let up = Host {
        up: true,
        ..Host::default()
    };
    let cases: [(Node, &[IpAddr]); 3] = [
        (Node::Network(net("10.0.0.0/24")), &[SEEN, OUTSIDE]),
        (Node::Host(OTHER), &[SEEN, OUTSIDE]),
        (Node::Host(SEEN), &everyone),
    ];
    for (target, want) in cases {
        let mut page = Page {
            hosts: everyone.map(|addr| (addr, up.clone())).into(),
            ..Page::default()
        };
        page.missed(&[target], &[SEEN].into());
        let still_up: Vec<IpAddr> = page
            .hosts
            .iter()
            .filter(|(_, host)| host.up)
            .map(|(addr, _)| *addr)
            .collect();
        assert_eq!(still_up, want, "{target}");
    }
}

#[test]
fn repeating_a_scan_replaces_its_note() {
    let scan = |options: &str, finished: &str| Past {
        options: options.into(),
        finished: finished.into(),
    };
    let network = Node::Network(net("10.0.0.0/24"));
    let mut page = Page {
        networks: [(net("10.0.0.0/24"), Network::default())].into(),
        ..Page::default()
    };
    page.found(found("up", &[], 0..=0));
    for past in [scan("-sn", "Mon"), scan("-sV", "Tue"), scan("-sn", "Wed")] {
        page.finished(&[network], &[SEEN].into(), &past);
    }
    let want = [scan("-sV", "Tue"), scan("-sn", "Wed")];
    assert_eq!(page.hosts[&SEEN].scans, want);
    assert_eq!(page.networks[&net("10.0.0.0/24")].scans, want);
}

#[test]
fn hosts_live_in_the_narrowest_network() {
    let page = Page {
        networks: ["10.0.0.0/8", "10.0.0.0/24", "fd00::/64"]
            .map(|n| (net(n), Network::default()))
            .into(),
        ..Page::default()
    };
    let cases = [
        ("10.0.0.1", Some("10.0.0.0/24")),
        ("10.0.1.1", Some("10.0.0.0/8")),
        ("192.168.0.1", None),
        ("fd00::1", Some("fd00::/64")),
    ];
    for (addr, want) in cases {
        let home = page.home(addr.parse().expect("an address"));
        assert_eq!(home, want.map(net), "{addr}");
    }
}

#[test]
fn files_hold_the_whole_page() {
    let mut page = Page {
        networks: [(net("10.0.0.0/24"), Network::default())].into(),
        ..Page::default()
    };
    let mut report = found("up", &[port(22, "open", "OpenSSH")], 1..=1000);
    report.host.mac = Some(Mac {
        addr: "00:11:32:AA:BB:01".into(),
        vendor: "Synology".into(),
    });
    report.host.route = vec![Hop {
        addr: SEEN,
        name: None,
    }];
    page.found(report);
    page.place(
        &Node::Network(net("10.0.0.0/24")),
        Some(Point { x: 1, y: 2 }),
    );
    let json = page.to_json();
    assert_eq!(Page::parse(json.as_bytes()).expect("its own file"), page);
}

#[test]
fn other_files_are_refused() {
    let cases = [
        ("", "not a rsined page"),
        ("{}", "missing field `rsined`"),
        (
            r#"{"rsined": 1, "page": {"hosts": {"nas": {}}}}"#,
            "not a rsined page",
        ),
        (r#"{"rsined": 2, "page": {}}"#, "newer rsined (format 2)"),
    ];
    for (json, want) in cases {
        let e = Page::parse(json.as_bytes()).expect_err(json).to_string();
        assert!(e.contains(want), "{json}: {e}");
    }
}
