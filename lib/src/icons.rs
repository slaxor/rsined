//! The hosts' icons, and which one a host gets.

use std::net::IpAddr;

use wimp::canvas::{Canvas, Rect};
use wimp::palette::{
    BLACK, CREAM, DARK_BLUE, GREEN, GREY1, GREY2, GREY3, GREY4, GREY5, LIGHT_BLUE, ORANGE, WHITE,
};

use crate::page::{Host, Page};

/// What a host looks like.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Router,
    Server,
    Printer,
    Phone,
    Computer,
}

/// A filled rectangle of an icon: x, y, width, height, colour.
type Part = (i32, i32, i32, i32, u32);

/// nmap's device types, in part, and their icons.
const DEVICES: [(&str, Icon); 9] = [
    ("router", Icon::Router),
    ("switch", Icon::Router),
    ("firewall", Icon::Router),
    ("WAP", Icon::Router),
    ("bridge", Icon::Router),
    ("gateway", Icon::Router),
    ("print", Icon::Printer),
    ("phone", Icon::Phone),
    ("PDA", Icon::Phone),
];

/// Ports only printers listen on: JetDirect and LPD.
const PRINTER_PORTS: [u16; 2] = [9100, 515];

impl Icon {
    /// The icon for the host at `addr`: by what nmap takes it for, else
    /// by its part in routes and by its ports.
    pub fn of(page: &Page, addr: IpAddr, host: &Host) -> Icon {
        let device = host.device.as_deref().unwrap_or_default();
        if let Some((_, icon)) = DEVICES.iter().find(|(part, _)| device.contains(part)) {
            return *icon;
        }
        if page.routes(addr) {
            return Icon::Router;
        }
        if host.open_ports().any(|p| PRINTER_PORTS.contains(&p.number)) {
            return Icon::Printer;
        }
        if host.open_ports().next().is_some() {
            return Icon::Server;
        }
        Icon::Computer
    }

    fn parts(self) -> &'static [Part] {
        match self {
            Icon::Router => ROUTER,
            Icon::Server => SERVER,
            Icon::Printer => PRINTER,
            Icon::Phone => PHONE,
            Icon::Computer => COMPUTER,
        }
    }

    /// Draws the icon at `x, y`, washed out if the host is down.
    pub fn draw(self, canvas: &mut Canvas, x: i32, y: i32, up: bool) {
        for &(dx, dy, w, h, colour) in self.parts() {
            let colour = if up { colour } else { faded(colour) };
            canvas.fill(Rect::new(x + dx, y + dy, w, h), colour);
        }
    }
}

/// `colour` as a grey close to white.
fn faded(colour: u32) -> u32 {
    let [_, r, g, b] = colour.to_be_bytes().map(u32::from);
    let grey = 0xAA + (r + g + b) / 3 / 3;
    grey << 16 | grey << 8 | grey
}

const COMPUTER: &[Part] = &[
    (4, 2, 26, 21, BLACK),
    (5, 3, 24, 19, GREY1),
    (5, 21, 24, 1, GREY3),
    (28, 3, 1, 19, GREY3),
    (8, 5, 18, 13, BLACK),
    (9, 6, 16, 11, DARK_BLUE),
    (10, 7, 6, 1, LIGHT_BLUE),
    (10, 9, 9, 1, LIGHT_BLUE),
    (10, 11, 4, 1, LIGHT_BLUE),
    (24, 19, 2, 1, GREEN),
    (12, 23, 10, 3, GREY4),
    (2, 26, 30, 6, BLACK),
    (3, 27, 28, 4, GREY1),
    (5, 28, 18, 1, GREY4),
    (5, 30, 18, 1, GREY4),
    (25, 28, 4, 1, GREY4),
];

const SERVER: &[Part] = &[
    (8, 1, 18, 32, BLACK),
    (9, 2, 16, 30, GREY2),
    (9, 2, 1, 30, WHITE),
    (9, 2, 16, 1, WHITE),
    (24, 3, 1, 29, GREY4),
    (11, 5, 12, 4, BLACK),
    (12, 6, 10, 2, GREY5),
    (11, 10, 12, 4, BLACK),
    (12, 11, 10, 2, GREY5),
    (11, 15, 12, 4, BLACK),
    (12, 16, 10, 2, GREY5),
    (11, 21, 2, 2, GREEN),
    (14, 21, 2, 2, ORANGE),
    (11, 26, 12, 1, GREY4),
    (11, 28, 12, 1, GREY4),
    (11, 30, 12, 1, GREY4),
];

const ROUTER: &[Part] = &[
    (7, 4, 2, 16, BLACK),
    (25, 4, 2, 16, BLACK),
    (6, 3, 4, 3, BLACK),
    (24, 3, 4, 3, BLACK),
    (1, 18, 32, 13, BLACK),
    (2, 19, 30, 11, DARK_BLUE),
    (2, 19, 30, 1, LIGHT_BLUE),
    (5, 23, 2, 2, GREEN),
    (9, 23, 2, 2, GREEN),
    (13, 23, 2, 2, ORANGE),
    (18, 23, 4, 4, BLACK),
    (23, 23, 4, 4, BLACK),
    (19, 24, 2, 2, CREAM),
    (24, 24, 2, 2, CREAM),
    (4, 31, 4, 2, BLACK),
    (26, 31, 4, 2, BLACK),
];

const PRINTER: &[Part] = &[
    (9, 2, 16, 13, BLACK),
    (10, 3, 14, 12, WHITE),
    (12, 6, 9, 1, GREY3),
    (12, 8, 10, 1, GREY3),
    (12, 10, 7, 1, GREY3),
    (2, 14, 30, 13, BLACK),
    (3, 15, 28, 11, GREY1),
    (3, 15, 28, 1, WHITE),
    (3, 25, 28, 1, GREY3),
    (26, 18, 2, 2, GREEN),
    (6, 21, 22, 2, BLACK),
    (8, 23, 18, 9, BLACK),
    (9, 22, 16, 9, WHITE),
    (11, 25, 12, 1, GREY3),
    (11, 27, 9, 1, GREY3),
];

const PHONE: &[Part] = &[
    (9, 1, 16, 32, BLACK),
    (10, 2, 14, 30, GREY5),
    (11, 5, 12, 21, BLACK),
    (12, 6, 10, 19, LIGHT_BLUE),
    (13, 8, 3, 3, WHITE),
    (18, 8, 3, 3, CREAM),
    (13, 13, 3, 3, ORANGE),
    (18, 13, 3, 3, GREEN),
    (15, 28, 4, 2, GREY2),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page::{Hop, Port};

    fn listening(ports: &[u16]) -> Host {
        Host {
            ports: ports
                .iter()
                .map(|&number| Port {
                    number,
                    state: "open".into(),
                    ..Port::default()
                })
                .collect(),
            ..Host::default()
        }
    }

    fn taken_for(device: &str) -> Host {
        Host {
            device: Some(device.into()),
            ..listening(&[80])
        }
    }

    #[test]
    fn hosts_get_the_icon_for_what_they_are() {
        let (gateway, other): (IpAddr, IpAddr) = ([10, 0, 0, 1].into(), [10, 0, 0, 2].into());
        let behind = Host {
            route: vec![Hop {
                addr: gateway,
                name: None,
            }],
            ..Host::default()
        };
        let page = Page {
            hosts: [([10, 0, 1, 1].into(), behind)].into(),
            ..Page::default()
        };
        let cases = [
            (
                "router by nmap",
                other,
                taken_for("broadband router"),
                Icon::Router,
            ),
            ("router by route", gateway, listening(&[80]), Icon::Router),
            (
                "printer by nmap",
                other,
                taken_for("printer"),
                Icon::Printer,
            ),
            (
                "printer by port",
                other,
                listening(&[80, 9100]),
                Icon::Printer,
            ),
            ("phone", other, taken_for("phone"), Icon::Phone),
            ("listens", other, listening(&[22]), Icon::Server),
            ("nothing known", other, Host::default(), Icon::Computer),
        ];
        for (name, addr, host, want) in cases {
            assert_eq!(Icon::of(&page, addr, &host), want, "{name}");
        }
    }
}
