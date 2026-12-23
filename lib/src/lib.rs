//! rsined: Interactive network map on nmap, after scotty and tkined. A
//! [`window::Window`] is one of its windows on wimp's frontend. It shows
//! a [`page::Page`], laid out by [`map`]; a [`scan::Scan`] runs nmap and
//! brings back what [`nmap`] reads from it.

pub mod config;
pub mod details;
pub mod form;
pub mod icons;
pub mod map;
pub mod nmap;
pub mod page;
pub mod profiles;
pub mod scan;
pub mod window;
