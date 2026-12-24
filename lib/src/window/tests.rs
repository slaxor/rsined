use std::path::PathBuf;
use std::rc::Rc;
use std::thread;
use std::time::{Duration, Instant};

use wimp::app::View;
use wimp::canvas::Canvas;
use wimp::command;
use wimp::furniture::Part;
use wimp::input::{Button, Input};
use wimp::keymap::{Key, Stroke};
use wimp::menus::Submenu;
use wimp::palette::{BLACK, DARK_BLUE};
use wimp::popups::MenuHost;

use super::commands::find;
use super::pointer::WINDOW_MENU;
use super::{Action, Overlay, Window};
use crate::config::Config;
use crate::page::{Host, Network, Node, Page, Point};

const SIZE: (i32, i32) = (960, 640);
/// What nmap would write about 10.0.0.1, whatever the targets.
const ONE_HOST: &str = r#"echo '<nmaprun><host><status state="up"/>
<address addr="10.0.0.1" addrtype="ipv4"/><hostnames><hostname name="gw.lan"/></hostnames></host>
<runstats><finished timestr="today" summary="Nmap done"/></runstats></nmaprun>'"#;

/// A configuration that runs a shell script in place of nmap.
fn config(script: &str) -> Rc<Config> {
    let mut config = Config::builtin();
    config.profiles.command = ["sh", "-c", script, "nmap"].map(Into::into).into();
    Rc::new(config)
}

fn host(last: u8) -> Node {
    Node::Host([10, 0, 0, last].into())
}

fn network() -> Node {
    Node::Network("10.0.0.0/24".parse().expect("a network"))
}

/// A window on 10.0.0.0/24 with the hosts .1 to .3.
fn window() -> Window {
    let page = Page {
        networks: [(
            "10.0.0.0/24".parse().expect("a network"),
            Network::default(),
        )]
        .into(),
        hosts: [1, 2, 3]
            .map(|last| ([10, 0, 0, last].into(), Host::default()))
            .into(),
    };
    sized(Window::showing(page, config(ONE_HOST)))
}

fn empty(script: &str) -> Window {
    sized(Window::new(config(script)))
}

fn sized(mut w: Window) -> Window {
    w.handle(Input::Resize {
        w: SIZE.0,
        h: SIZE.1,
    });
    w
}

fn run(w: &mut Window, src: &str) -> Action {
    w.run(&command::parse(src).expect("a command"))
}

fn type_in(w: &mut Window, text: &str) {
    for c in text.chars() {
        w.handle(Input::Char(c));
    }
}

fn key(w: &mut Window, key: Key) -> Action {
    w.handle(Input::Key(Stroke::plain(key)))
}

/// Where a node's name is in the window.
fn spot(w: &Window, node: &Node) -> (i32, i32) {
    let (view, area) = (w.view_rect(), w.map.area(node).expect("on the map"));
    (
        view.x + area.x + 60 - w.scroll.0,
        view.y + area.y + 6 - w.scroll.1,
    )
}

fn press(w: &mut Window, (x, y): (i32, i32), button: Button) -> Action {
    w.handle(Input::Press { x, y, button })
}

fn click(w: &mut Window, node: &Node, button: Button) {
    let at = spot(w, node);
    press(w, at, button);
    w.handle(Input::Release { button });
}

fn drag(w: &mut Window, from: (i32, i32), to: (i32, i32)) {
    press(w, from, Button::Select);
    w.handle(Input::Motion { x: to.0, y: to.1 });
    w.handle(Input::Release {
        button: Button::Select,
    });
}

fn selected(w: &Window) -> Vec<Node> {
    w.selection.iter().copied().collect()
}

/// Takes in what the scans send until they have ended.
fn wait(w: &mut Window) {
    let start = Instant::now();
    while !w.scans.is_empty() {
        assert!(start.elapsed() < Duration::from_secs(20), "still running");
        w.woken();
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn discovering_fills_the_page() {
    let mut w = empty(ONE_HOST);
    run(&mut w, "DISCOVER");
    w.handle(Input::Key(Stroke {
        key: Key::Char('u'),
        ctrl: true,
        shift: false,
    }));
    type_in(&mut w, "10.0.0.0/24");
    key(&mut w, Key::Return);
    assert!(w.overlay.is_none(), "the box is done");
    assert_eq!(selected(&w), [network()], "the network shows at once");
    wait(&mut w);
    assert_eq!(w.page.hosts[&[10, 0, 0, 1].into()].name(), Some("gw.lan"));
    assert_eq!(w.message.as_deref(), Some("Nmap done"));
    assert!(w.modified);
}

#[test]
fn a_button_in_the_pane_scans_the_selected_host() {
    let mut w = window();
    click(&mut w, &host(1), Button::Select);
    let (name, r) = w.scan_buttons()[0].clone();
    press(&mut w, (r.x + 3, r.y + 3), Button::Select);
    assert_eq!(w.scans.len(), 1, "{name}");
    wait(&mut w);
    let scans = &w.page.hosts[&[10, 0, 0, 1].into()].scans;
    assert_eq!(scans[0].finished, "today");
}

#[test]
fn mistakes_in_the_box_keep_it_open() {
    let mut w = empty("exit 1");
    run(&mut w, "DISCOVER");
    type_in(&mut w, " -oN");
    key(&mut w, Key::Return);
    assert!(matches!(w.overlay, Some(Overlay::Form(..))));
    let message = w.message.clone().unwrap_or_default();
    assert!(message.contains("\"-oN\" is not a network"), "{message}");
}

#[test]
fn nmap_failing_is_said() {
    let mut w = window();
    w.config = config("echo 'requires root privileges.' >&2; exit 1");
    click(&mut w, &host(1), Button::Select);
    run(&mut w, "SCAN \"Services and OS\"");
    wait(&mut w);
    assert_eq!(
        w.message.as_deref(),
        Some("nmap: requires root privileges.")
    );
    assert!(!w.modified, "nothing was found out");
}

#[test]
fn stopping_ends_every_scan() {
    let mut w = window();
    w.config = config("exec sleep 60");
    click(&mut w, &host(1), Button::Select);
    run(&mut w, "SCAN \"Services\":SCAN \"SNMP\"");
    assert_eq!(w.scans.len(), 2);
    run(&mut w, "STOP");
    assert!(w.scans.is_empty());
    assert_eq!(w.message.as_deref(), Some("Stopped 2 scans"));
}

#[test]
fn a_double_click_asks_how_to_scan() {
    let mut w = window();
    let (x, y) = spot(&w, &host(2));
    press(&mut w, (x, y), Button::Select);
    w.handle(Input::Repeat { x, y, count: 2 });
    assert!(matches!(w.overlay, Some(Overlay::Form(..))));
    key(&mut w, Key::Return);
    assert_eq!(w.scans[0].order.targets, ["10.0.0.2"]);
}

#[test]
fn clicks_select_and_adjust_toggles() {
    use Button::{Adjust, Select};
    type Clicks<'a> = &'a [(Node, Button)];
    let cases: [(&str, Clicks, &[Node]); 4] = [
        ("one", &[(host(1), Select)], &[host(1)]),
        (
            "another",
            &[(host(1), Select), (host(2), Select)],
            &[host(2)],
        ),
        (
            "one more",
            &[(host(1), Select), (host(2), Adjust)],
            &[host(1), host(2)],
        ),
        (
            "one less",
            &[(host(1), Select), (host(2), Adjust), (host(1), Adjust)],
            &[host(2)],
        ),
    ];
    for (name, clicks, want) in cases {
        let mut w = window();
        for (node, button) in clicks {
            click(&mut w, node, *button);
        }
        assert_eq!(selected(&w), want, "{name}");
        assert!(!w.modified, "{name}: selecting changes nothing");
    }
}

#[test]
fn a_rectangle_selects_what_it_touches() {
    let mut w = window();
    let (view, to) = (w.view_rect(), spot(&w, &host(2)));
    let below = (view.x + 2, view.y + 180);
    drag(&mut w, below, to);
    assert_eq!(selected(&w), [host(1), host(2)]);
}

#[test]
fn dragging_moves_and_arrange_undoes_it() {
    let mut w = window();
    let before = w.map.place(&host(1)).expect("a place");
    let (x, y) = spot(&w, &host(1));
    drag(&mut w, (x, y), (x + 2, y + 1));
    assert!(!w.modified, "a click with a shaky hand");
    drag(&mut w, (x, y), (x + 30, y + 200));
    let want = Point {
        x: before.x + 30,
        y: before.y + 200,
    };
    assert_eq!(w.map.place(&host(1)), Some(want));
    run(&mut w, "ARRANGE");
    assert_eq!(w.map.place(&host(1)), Some(before));
}

#[test]
fn labels_come_from_a_box() {
    let mut w = window();
    click(&mut w, &host(3), Button::Select);
    run(&mut w, "LABEL");
    type_in(&mut w, "printer");
    key(&mut w, Key::Return);
    assert_eq!(w.page.label(&host(3)), Some("printer"));
}

#[test]
fn deleting_takes_the_selection_off_the_page() {
    let mut w = window();
    click(&mut w, &host(1), Button::Select);
    run(&mut w, "DELETE");
    let left: Vec<Node> = w.page.nodes().collect();
    assert_eq!(left, [network(), host(2), host(3)]);
    assert!(w.selection.is_empty());
}

#[test]
fn pages_are_saved_and_opened() {
    let dir = std::env::temp_dir().join(format!("rsined-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a directory");
    let path: PathBuf = dir.join("network.json");
    let mut w = window();
    click(&mut w, &host(1), Button::Select);
    run(&mut w, "LABEL");
    type_in(&mut w, "router");
    key(&mut w, Key::Return);
    w.path = Some(path.clone());
    run(&mut w, "SAVE");
    assert!(!w.modified, "{:?}", w.message);

    let back = Window::open(path.clone(), config("")).expect("it opens");
    assert_eq!((&back.page, &back.map), (&w.page, &w.map));
    std::fs::write(&path, "{}").expect("written");
    assert!(Window::open(path, config("")).is_err(), "not a page");
    w.path = Some(dir.join("lan,a9e"));
    assert_eq!(
        w.title(),
        format!("{}", dir.join("lan").display()),
        "no type in the title"
    );
    std::fs::remove_dir_all(&dir).expect("cleanup");
}

#[test]
fn closing_asks_when_changes_would_be_lost() {
    let mut w = window();
    assert_eq!(w.handle(Input::CloseRequest), Action::Close);
    run(&mut w, "SELECTALL:DELETE");
    assert_eq!(w.handle(Input::CloseRequest), Action::Redraw);
    assert!(matches!(w.overlay, Some(Overlay::Closing(_))));
    assert_eq!(w.handle(Input::Char('d')), Action::Close, "Discard");
}

#[test]
fn sliders_scroll_the_page() {
    let mut w = window();
    w.page.place(&host(1), Some(Point { x: 20, y: 5000 }));
    w.changed();
    let well = w.furniture.rect(Part::VWell);
    let x = well.x + well.w / 2;
    drag(&mut w, (x, well.y + 5), (x, well.bottom()));
    let bottom = w.map.size.1 - w.view_rect().h;
    assert_eq!(w.scroll.1, bottom);
    w.handle(Input::Motion { x: 10, y: 100 });
    w.handle(Input::Wheel(-1));
    assert!(w.scroll.1 < bottom);
}

#[test]
fn menus_and_keys_only_name_known_commands() {
    let config = Config::builtin();
    for name in config.menus.names() {
        let def = config.menus.get(name).expect("a listed menu");
        for entry in &def.entries {
            for call in entry.command.iter().flatten() {
                assert!(find(&call.name).is_some(), "{name}: {}", call.name);
            }
            match &entry.submenu {
                Some(Submenu::Menu(sub)) => {
                    assert!(config.menus.get(sub).is_some(), "{name}: {sub}");
                }
                Some(Submenu::Dynamic(sub)) => {
                    assert!(window().dynamic(sub).is_some(), "{name}: {sub}");
                }
                None => {}
            }
        }
    }
    for (stroke, calls) in config.keys.bindings() {
        assert!(calls.iter().all(|c| find(&c.name).is_some()), "{stroke}");
    }
}

#[test]
fn the_menu_is_for_what_it_opens_on() {
    let mut w = window();
    let at = spot(&w, &host(2));
    let pressed = press(&mut w, at, Button::Menu);
    assert_eq!(
        pressed,
        Action::Redraw.and(Action::Menu(WINDOW_MENU.into()))
    );
    assert_eq!(selected(&w), [host(2)]);
    let scans = w.dynamic("SCANS").expect("a menu");
    assert_eq!(scans.entries[0].label, "Services");
}

#[test]
fn snapshots_bring_the_page_back() {
    let mut w = window();
    w.page.set_label(&host(1), "router");
    let kept = w.snapshot().expect("a snapshot");
    let back = Window::restore(&kept, config("")).expect("restored");
    assert_eq!(back.page, w.page);
    let mut other = empty("");
    assert!(other.absorb(&kept));
    assert_eq!(other.page, w.page);
}

#[test]
fn draws_at_any_size() {
    let mut w = window();
    w.selection = [host(1)].into();
    for (width, height) in [(960, 640), (300, 200), (160, 120)] {
        w.handle(Input::Resize {
            w: width,
            h: height,
        });
        let mut px = vec![0u32; (width * height) as usize];
        w.draw(&mut Canvas::new(&mut px, width as u32, height as u32));
        assert!(px.contains(&BLACK) && px.contains(&DARK_BLUE), "{width}");
    }
    let help = Window::help_text(&Config::builtin());
    assert!(help.contains("DISCOVER") && help.contains("Ping sweep"));
}
