//! Everything windows share: the toolkit font, key bindings, menus and
//! the scans on offer.

use std::fmt;

use wimp::font::Font;
use wimp::keymap::{Keymap, KeymapError};
use wimp::menus::{MenuSet, MenusError};

use crate::profiles::{Profiles, ProfilesError};

/// Bundled keys source, overridable by the user.
pub const DEFAULT_KEYS: &str = include_str!("../assets/keys");
/// Bundled menus source, overridable by the user.
pub const DEFAULT_MENUS: &str = include_str!("../assets/menus");
/// Bundled scans source, overridable by the user.
pub const DEFAULT_SCANS: &str = include_str!("../assets/scans");

/// Shared configuration.
pub struct Config {
    pub font: Font,
    pub keys: Keymap,
    pub menus: MenuSet,
    pub profiles: Profiles,
    /// Has the windows look for news from their scans; called from the
    /// scans' threads.
    pub wake: fn(),
}

/// A configuration source that failed to parse.
#[derive(Debug)]
pub enum ConfigError {
    Keys(KeymapError),
    Menus(MenusError),
    Scans(ProfilesError),
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConfigError::Keys(e) => e.fmt(f),
            ConfigError::Menus(e) => e.fmt(f),
            ConfigError::Scans(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for ConfigError {}

impl Config {
    /// The bundled configuration, for windows without an event loop.
    pub fn builtin() -> Config {
        Config::from_sources(DEFAULT_KEYS, DEFAULT_MENUS, DEFAULT_SCANS, || {})
            .expect("bundled config is valid")
    }

    /// The configuration from keys, menus and scans sources; the menus
    /// file's `#ifdef Web` parts only in the browser.
    pub fn from_sources(
        keys: &str,
        menus: &str,
        scans: &str,
        wake: fn(),
    ) -> Result<Config, ConfigError> {
        let defines: &[&str] = if cfg!(target_arch = "wasm32") {
            &["Web"]
        } else {
            &[]
        };
        Ok(Config {
            font: Font::spleen(),
            keys: Keymap::parse(keys).map_err(ConfigError::Keys)?,
            menus: MenuSet::parse(menus, defines).map_err(ConfigError::Menus)?,
            profiles: Profiles::parse(scans).map_err(ConfigError::Scans)?,
            wake,
        })
    }
}
