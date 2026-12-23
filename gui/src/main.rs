//! rsined: A network visualizer.
#![cfg_attr(windows, windows_subsystem = "windows")]

use std::error::Error;
use std::path::PathBuf;
use std::rc::Rc;

use rsined::config::{Config, DEFAULT_KEYS, DEFAULT_MENUS, DEFAULT_SCANS};
use rsined::scan;
use rsined::window::Window;
use wimp::crash::{self, Destination};
use wimp::frontend;

const APP: &str = "rsined";
/// Where crash reports go: release builds get it from the CI (variables
/// CRASH_REPORTS_ENDPOINT, _BUCKET, _KEY_ID, secret _SECRET); others
/// keep reports on disk.
const CRASH_REPORTS: Option<Destination> = wimp::crash_destination!();
const WINDOW_SIZE: (u32, u32) = (1080, 720);

fn main() -> Result<(), Box<dyn Error>> {
    crash::init(APP, env!("CARGO_PKG_VERSION"), CRASH_REPORTS);
    let keys = frontend::read_config(APP, "keys", DEFAULT_KEYS)?;
    let menus = frontend::read_config(APP, "menus", DEFAULT_MENUS)?;
    let scans = frontend::read_config(APP, "scans", DEFAULT_SCANS)?;
    let config = Rc::new(Config::from_sources(&keys, &menus, &scans)?);
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!(
            "usage: {APP} [--help | --agent-config] [PAGE...]\n\n{}",
            Window::help_text(&config)
        );
        return Ok(());
    }
    if args == ["--agent-config"] {
        print!("{}", scan::agent_section(&config.profiles));
        return Ok(());
    }
    let windows = open_windows(args, &config)?;
    frontend::run_restoring(APP, WINDOW_SIZE, windows, move |bytes| {
        Window::restore(bytes, Rc::clone(&config))
    })
}

/// A window for each page named, or an empty one.
fn open_windows(paths: Vec<String>, config: &Rc<Config>) -> Result<Vec<Window>, Box<dyn Error>> {
    if paths.is_empty() {
        return Ok(vec![Window::new(Rc::clone(config))]);
    }
    paths
        .into_iter()
        .map(|path| {
            Window::open(PathBuf::from(&path), Rc::clone(config))
                .map_err(|e| format!("{path}: {e}").into())
        })
        .collect()
}
