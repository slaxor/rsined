//! Where things are on the page: a network is a bus with its hosts in
//! columns below, hosts of no known network come first. What the user
//! moved stays where it is, everything else is laid out around the
//! page's content every time.

use std::collections::{BTreeMap, BTreeSet};
use std::net::IpAddr;

use ipnet::IpNet;
use wimp::canvas::Rect;

use crate::page::{Host, Node, Page, Point};

const MARGIN: i32 = 24;
/// A host with the text beside it, and the space to the next one.
const CELL: (i32, i32) = (192, 46);
/// What of a cell belongs to the host.
pub const HOST: (i32, i32) = (170, 34);
/// The host's icon at the left of it.
pub const ICON: (i32, i32) = (34, 34);
/// How far left of the host its line to the bus runs.
const TRUNK: i32 = 10;
/// The same for lines of a route, to tell them apart.
const ROUTE_TRUNK: i32 = 16;
/// From a bus to its title above and to its hosts below.
const TITLE: i32 = 20;
const DROP: i32 = 16;
const GAP: i32 = 28;
const MIN_COLUMNS: usize = 3;
const ROWS: usize = 12;
/// Line widths.
pub const BUS: i32 = 5;
const WIRE: i32 = 1;
const ROUTE: i32 = 2;

/// The page laid out.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Map {
    /// Top left corners.
    pub hosts: BTreeMap<IpAddr, Point>,
    /// The bus lines.
    pub networks: BTreeMap<IpNet, Rect>,
    /// The lines that attach hosts to their network.
    pub wires: Vec<Rect>,
    /// The lines from routers to what they lead to.
    pub routes: Vec<Rect>,
    /// How far the content reaches.
    pub size: (i32, i32),
}

/// A connection some route uses, beyond hosts being in their network.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Link {
    from: IpAddr,
    to: Node,
}

impl Map {
    pub fn of(page: &Page) -> Map {
        let mut map = Map::default();
        let mut homes: BTreeMap<Option<IpNet>, Vec<(IpAddr, &Host)>> = BTreeMap::new();
        for (addr, host) in &page.hosts {
            homes
                .entry(page.home(*addr))
                .or_default()
                .push((*addr, host));
        }
        let strays = homes.remove(&None).unwrap_or_default();
        let mut y = MARGIN;
        if !strays.is_empty() {
            y += map.put_hosts(MARGIN + ROUTE_TRUNK, y, &strays) + GAP;
        }
        for (net, network) in &page.networks {
            let members = homes.remove(&Some(*net)).unwrap_or_default();
            let at = network.at.unwrap_or(Point { x: MARGIN, y });
            let height = map.put_network(*net, at, &members);
            if network.at.is_none() {
                y += height + GAP;
            }
        }
        map.wire(page);
        map.size = map.extent();
        map
    }

    /// Lays out a network at `at`, the top left of its title; its height.
    fn put_network(&mut self, net: IpNet, at: Point, members: &[(IpAddr, &Host)]) -> i32 {
        let bus = Rect::new(
            at.x,
            at.y + TITLE,
            columns(members.len()) as i32 * CELL.0,
            BUS,
        );
        self.networks.insert(net, bus);
        let hosts = self.put_hosts(at.x + ROUTE_TRUNK + 4, bus.bottom() + DROP, members);
        TITLE + BUS + DROP + hosts
    }

    /// Puts hosts in columns from `x, y`, past the ones the user put
    /// elsewhere; the height they take.
    fn put_hosts(&mut self, x: i32, y: i32, hosts: &[(IpAddr, &Host)]) -> i32 {
        let columns = columns(hosts.len());
        let mut free = (0..).map(|i: usize| Point {
            x: x + (i % columns) as i32 * CELL.0,
            y: y + (i / columns) as i32 * CELL.1,
        });
        let mut bottom = y;
        for (addr, host) in hosts {
            let at = match host.at {
                Some(at) => at,
                None => {
                    let at = free.next().unwrap_or_default();
                    bottom = at.y + CELL.1;
                    at
                }
            };
            self.hosts.insert(*addr, at);
        }
        bottom - y
    }

    fn wire(&mut self, page: &Page) {
        for addr in page.hosts.keys() {
            if let Some(net) = page.home(*addr) {
                let wire = self.line(*addr, Node::Network(net), TRUNK, WIRE);
                self.wires.extend(wire);
            }
        }
        for link in links(page) {
            let route = self.line(link.from, link.to, ROUTE_TRUNK, ROUTE);
            self.routes.extend(route);
        }
    }

    /// A line leaves a host to the left, runs up or down `trunk` pixels
    /// beside it and meets its end sideways.
    fn line(&self, from: IpAddr, to: Node, trunk: i32, width: i32) -> Vec<Rect> {
        let Some(from) = self.hosts.get(&from) else {
            return Vec::new();
        };
        let x = from.x - trunk;
        let y = from.y + ICON.1 / 2;
        let (end_y, near, far) = match to {
            Node::Network(net) => match self.networks.get(&net) {
                Some(bus) => (bus.y + BUS / 2, bus.x, bus.right()),
                None => return Vec::new(),
            },
            Node::Host(addr) => match self.hosts.get(&addr) {
                Some(to) => (to.y + ICON.1 / 2, to.x, to.x),
                None => return Vec::new(),
            },
        };
        vec![
            horizontal(x, from.x, y, width),
            Rect::new(x, y.min(end_y), width, (y - end_y).abs() + width),
            horizontal(x, x.clamp(near, far), end_y, width),
        ]
    }

    fn extent(&self) -> (i32, i32) {
        let hosts = self.hosts.values().map(|at| (at.x + HOST.0, at.y + HOST.1));
        let networks = self
            .networks
            .values()
            .map(|bus| (bus.right(), bus.bottom()));
        let (w, h) = hosts
            .chain(networks)
            .fold((0, 0), |(w, h), (x, y)| (w.max(x), h.max(y)));
        (w + MARGIN, h + MARGIN)
    }

    /// The area `node` answers to: a host with its text, a bus with its
    /// title.
    pub fn area(&self, node: &Node) -> Option<Rect> {
        match node {
            Node::Host(addr) => self
                .hosts
                .get(addr)
                .map(|at| Rect::new(at.x, at.y, HOST.0, HOST.1)),
            Node::Network(net) => self
                .networks
                .get(net)
                .map(|bus| Rect::new(bus.x, bus.y - TITLE, bus.w, TITLE + BUS + 2)),
        }
    }

    /// Where `node` is, in the terms of [`Page::place`].
    pub fn place(&self, node: &Node) -> Option<Point> {
        self.area(node).map(|r| Point { x: r.x, y: r.y })
    }

    fn nodes(&self) -> impl Iterator<Item = Node> {
        let hosts = self.hosts.keys().copied().map(Node::Host);
        hosts.chain(self.networks.keys().copied().map(Node::Network))
    }

    /// The node at `x, y`, hosts before networks.
    pub fn hit(&self, x: i32, y: i32) -> Option<Node> {
        self.nodes()
            .find(|node| self.area(node).is_some_and(|r| r.contains(x, y)))
    }

    /// The nodes that touch `r`.
    pub fn within(&self, r: Rect) -> BTreeSet<Node> {
        self.nodes()
            .filter(|node| {
                self.area(node)
                    .is_some_and(|area| !area.intersect(&r).is_empty())
            })
            .collect()
    }
}

/// How many columns `hosts` hosts get: enough to keep them to a screen
/// height.
fn columns(hosts: usize) -> usize {
    hosts.div_ceil(ROWS).max(MIN_COLUMNS)
}

fn horizontal(a: i32, b: i32, y: i32, width: i32) -> Rect {
    Rect::new(a.min(b), y, (a - b).abs() + width, width)
}

/// What the routes say beyond who is in which network: hosts one after
/// the other on a route are connected, the later one through its
/// network if that is on the page.
fn links(page: &Page) -> BTreeSet<Link> {
    page.hosts
        .values()
        .flat_map(|host| host.route.windows(2))
        .filter_map(|pair| {
            let (from, to) = (pair[0].addr, pair[1].addr);
            match (page.home(from), page.home(to)) {
                (Some(a), Some(b)) if a == b => None,
                (_, Some(net)) => Some(Link {
                    from,
                    to: Node::Network(net),
                }),
                (_, None) => Some(Link {
                    from,
                    to: Node::Host(to),
                }),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests;
