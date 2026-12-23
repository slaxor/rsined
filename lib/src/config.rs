//! Everything windows share: the toolkit font, key bindings and menus.

use std::fmt;

use wimp::font::Font;
use wimp::keymap::{Keymap, KeymapError};
use wimp::menus::{MenuSet, MenusError};

/// Bundled keys source, overridable by the user.
pub const DEFAULT_KEYS: &str = include_str!("../assets/keys");
/// Bundled menus source, overridable by the user.
pub const DEFAULT_MENUS: &str = include_str!("../assets/menus");

/// Shared configuration.
pub struct Config {
    pub font: Font,
    pub keys: Keymap,
    pub menus: MenuSet,
}

/// A configuration source that failed to parse.
#[derive(Debug)]
pub enum ConfigError {
    Keys(KeymapError),
    Menus(MenusError),
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConfigError::Keys(e) => e.fmt(f),
            ConfigError::Menus(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for ConfigError {}

impl Config {
    /// The bundled configuration.
    pub fn builtin() -> Config {
        Config::from_sources(DEFAULT_KEYS, DEFAULT_MENUS).expect("bundled config is valid")
    }

    /// The configuration from keys and menus sources; the menus file's
    /// `#ifdef Web` parts only in the browser.
    pub fn from_sources(keys: &str, menus: &str) -> Result<Config, ConfigError> {
        let defines: &[&str] = if cfg!(target_arch = "wasm32") {
            &["Web"]
        } else {
            &[]
        };
        Ok(Config {
            font: Font::spleen(),
            keys: Keymap::parse(keys).map_err(ConfigError::Keys)?,
            menus: MenuSet::parse(menus, defines).map_err(ConfigError::Menus)?,
        })
    }
}
