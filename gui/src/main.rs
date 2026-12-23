//! nined: A network visualizer.
#![cfg_attr(windows, windows_subsystem = "windows")]

use std::error::Error;
use std::rc::Rc;

use nined::config::{Config, DEFAULT_KEYS, DEFAULT_MENUS};
use nined::window::Window;
use wimp::crash::{self, Destination};
use wimp::frontend;

const APP: &str = "nined";
/// Where crash reports go: release builds get it from the CI (variables
/// CRASH_REPORTS_ENDPOINT, _BUCKET, _KEY_ID, secret _SECRET); others
/// keep reports on disk.
const CRASH_REPORTS: Option<Destination> = wimp::crash_destination!();
const WINDOW_SIZE: (u32, u32) = (400, 240);

fn main() -> Result<(), Box<dyn Error>> {
    crash::init(APP, env!("CARGO_PKG_VERSION"), CRASH_REPORTS);
    let keys = frontend::read_config(APP, "keys", DEFAULT_KEYS)?;
    let menus = frontend::read_config(APP, "menus", DEFAULT_MENUS)?;
    let config = Rc::new(Config::from_sources(&keys, &menus)?);
    if std::env::args().skip(1).any(|a| a == "--help" || a == "-h") {
        println!("usage: {APP} [--help]\n\n{}", Window::help_text(&config));
        return Ok(());
    }
    let windows = vec![Window::new(Rc::clone(&config))];
    frontend::run_restoring(APP, WINDOW_SIZE, windows, move |bytes| {
        Window::restore(bytes, Rc::clone(&config))
    })
}
