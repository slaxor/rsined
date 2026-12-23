use std::rc::Rc;

use wimp::app::View;
use wimp::canvas::Canvas;
use wimp::command;
use wimp::input::{Button, Input};
use wimp::menus::Submenu;
use wimp::palette::BLACK;

use super::commands::find;
use super::{Action, Window};
use crate::config::Config;

fn window() -> Window {
    let mut w = Window::new(Rc::new(Config::builtin()));
    w.handle(Input::Resize { w: 400, h: 240 });
    w
}

fn run(w: &mut Window, src: &str) -> Action {
    w.run(&command::parse(src).expect("a command"))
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
            if let Some(Submenu::Menu(sub)) = &entry.submenu {
                assert!(config.menus.get(sub).is_some(), "{name}: {sub}");
            }
        }
    }
    for (stroke, calls) in config.keys.bindings() {
        assert!(calls.iter().all(|c| find(&c.name).is_some()), "{stroke}");
    }
}

#[test]
fn commands_do_what_they_say() {
    type Expected = fn(&Action) -> bool;
    let cases: [(&str, Expected); 4] = [
        ("COUNT", |a| *a == Action::Redraw),
        ("NEWWINDOW", |a| matches!(a, Action::Open(_))),
        ("CLOSEWINDOW", |a| *a == Action::Close),
        ("NOSUCH", |a| *a == Action::Redraw),
    ];
    for (src, want) in cases {
        let action = run(&mut window(), src);
        assert!(want(&action), "{src}: {action:?}");
    }
}

#[test]
fn keys_run_commands() {
    let mut w = window();
    let config = Config::builtin();
    let (stroke, _) = config
        .keys
        .bindings()
        .into_iter()
        .find(|(_, calls)| calls.iter().any(|c| c.name == "NEWWINDOW"))
        .expect("a key for NEWWINDOW");
    assert!(matches!(w.handle(Input::Key(stroke)), Action::Open(_)));
}

#[test]
fn the_menu_opens_on_menu_clicks() {
    let mut w = window();
    w.handle(Input::Press {
        x: 100,
        y: 100,
        button: Button::Menu,
    });
    assert!(w.popups.is_open());
}

#[test]
fn snapshots_bring_the_count_back() {
    let mut w = window();
    run(&mut w, "COUNT:COUNT");
    let kept = w.snapshot().expect("a snapshot");
    let back = Window::restore(&kept, Rc::new(Config::builtin())).expect("restored");
    assert_eq!(back.count, 2);
    let mut other = window();
    assert!(other.absorb(&kept));
    assert_eq!(other.count, 2);
}

#[test]
fn draws_text_and_furniture() {
    let w = window();
    let mut px = vec![0u32; 400 * 240];
    w.draw(&mut Canvas::new(&mut px, 400, 240));
    assert!(px.contains(&BLACK));
    assert!(Window::help_text(&Config::builtin()).contains("NEWWINDOW"));
}
