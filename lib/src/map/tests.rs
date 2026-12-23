use super::*;
use crate::page::{Hop, Network};

fn net(text: &str) -> IpNet {
    text.parse().expect("a network")
}

fn addr(text: &str) -> IpAddr {
    text.parse().expect("an address")
}

fn page(networks: &[&str], hosts: &[&str]) -> Page {
    Page {
        networks: networks
            .iter()
            .map(|n| (net(n), Network::default()))
            .collect(),
        hosts: hosts.iter().map(|h| (addr(h), Host::default())).collect(),
    }
}

/// Hosts 10.0.0.1 to 10.0.0.`n`.
fn crowd(n: u8) -> Page {
    let hosts: Vec<String> = (1..=n).map(|i| format!("10.0.0.{i}")).collect();
    let hosts: Vec<&str> = hosts.iter().map(String::as_str).collect();
    page(&["10.0.0.0/24"], &hosts)
}

fn overlap(map: &Map) -> Option<(Node, Node)> {
    let areas: Vec<(Node, Rect)> = map
        .nodes()
        .filter_map(|node| Some((node, map.area(&node)?)))
        .collect();
    areas.iter().enumerate().find_map(|(i, (a, r))| {
        areas[i + 1..]
            .iter()
            .find(|(_, other)| !r.intersect(other).is_empty())
            .map(|(b, _)| (*a, *b))
    })
}

#[test]
fn nothing_overlaps_and_everything_is_in_reach() {
    let cases = [
        ("empty", page(&[], &[])),
        ("a network without hosts", page(&["10.0.0.0/24"], &[])),
        ("strays", page(&[], &["8.8.8.8", "1.1.1.1"])),
        (
            "two networks and a stray",
            page(
                &["10.0.0.0/24", "10.1.0.0/24"],
                &["10.0.0.1", "10.1.0.1", "10.1.0.2", "8.8.8.8"],
            ),
        ),
        ("a full network", crowd(254)),
    ];
    for (name, page) in cases {
        let map = Map::of(&page);
        assert_eq!(map.nodes().count(), page.nodes().count(), "{name}");
        assert_eq!(overlap(&map), None, "{name}");
        let (w, h) = map.size;
        let paper = Rect::new(0, 0, w, h);
        for node in map.nodes() {
            let area = map.area(&node).expect("a place");
            assert_eq!(area.intersect(&paper), area, "{name}: {node}");
        }
    }
}

#[test]
fn hosts_are_in_the_order_of_their_addresses() {
    let map = Map::of(&page(
        &["10.0.0.0/24"],
        &["10.0.0.100", "10.0.0.9", "10.0.0.20"],
    ));
    let x = |a: &str| map.hosts[&addr(a)].x;
    assert!(x("10.0.0.9") < x("10.0.0.20") && x("10.0.0.20") < x("10.0.0.100"));
}

#[test]
fn moved_nodes_stay_and_others_close_ranks() {
    let at = Point { x: 500, y: 400 };
    let mut page = crowd(3);
    let before = Map::of(&page);
    page.place(&Node::Host(addr("10.0.0.1")), Some(at));
    let after = Map::of(&page);
    assert_eq!(after.hosts[&addr("10.0.0.1")], at);
    assert_eq!(
        after.hosts[&addr("10.0.0.2")],
        before.hosts[&addr("10.0.0.1")]
    );
}

#[test]
fn hosts_follow_their_network() {
    let mut page = crowd(1);
    let network = Node::Network(net("10.0.0.0/24"));
    let before = Map::of(&page);
    let at = before.place(&network).expect("a place");
    let moved = Point {
        x: at.x + 100,
        y: at.y + 50,
    };
    page.place(&network, Some(moved));
    let after = Map::of(&page);
    assert_eq!(after.place(&network), Some(moved), "where it was put");
    let host = |map: &Map| map.hosts[&addr("10.0.0.1")];
    assert_eq!(host(&after).x, host(&before).x + 100);
    assert_eq!(host(&after).y, host(&before).y + 50);
}

#[test]
fn routes_connect_routers_to_what_is_behind_them() {
    type Case = (
        &'static str,
        &'static [&'static str],
        &'static [&'static str],
    );
    let networks = &["10.0.0.0/24", "10.1.0.0/24"];
    let cases: [Case; 4] = [
        (
            "into the next network",
            &["10.0.0.1", "10.1.0.9"],
            &["10.0.0.1 - 10.1.0.0/24"],
        ),
        ("on the same wire", &["10.0.0.1", "10.0.0.9"], &[]),
        (
            "out of every network",
            &["10.0.0.1", "8.8.4.4", "8.8.8.8"],
            &["8.8.4.4 - 8.8.8.8", "10.0.0.1 - 8.8.4.4"],
        ),
        ("a direct neighbour", &["10.0.0.9"], &[]),
    ];
    for (name, route, want) in cases {
        let mut page = page(networks, route);
        let target = addr(route.last().expect("a target"));
        let host = page.hosts.get_mut(&target).expect("on the page");
        host.route = route
            .iter()
            .map(|a| Hop {
                addr: addr(a),
                name: None,
            })
            .collect();
        let got: Vec<String> = links(&page)
            .iter()
            .map(|link| format!("{} - {}", link.from, link.to))
            .collect();
        assert_eq!(got, want, "{name}");
        let lines = Map::of(&page).routes.len();
        assert_eq!(lines, 3 * want.len(), "{name}: three lines each");
    }
}

#[test]
fn clicks_find_what_is_there() {
    let map = Map::of(&crowd(1));
    let host = map.hosts[&addr("10.0.0.1")];
    let bus = map.networks[&net("10.0.0.0/24")];
    let cases = [
        ("the icon", (host.x + 5, host.y + 5), Some("10.0.0.1")),
        ("its text", (host.x + 100, host.y + 5), Some("10.0.0.1")),
        ("the bus", (bus.x + 200, bus.y + 1), Some("10.0.0.0/24")),
        ("the title", (bus.x + 5, bus.y - 10), Some("10.0.0.0/24")),
        ("nothing", (0, 0), None),
    ];
    for (name, (x, y), want) in cases {
        let got = map.hit(x, y).map(|node| node.to_string());
        assert_eq!(got.as_deref(), want, "{name}");
    }
}
