#![cfg_attr(windows, windows_subsystem = "windows")]
#![cfg_attr(not(windows), allow(dead_code))]
mod cover;
mod ics;
mod layout;
mod look;
mod lyrics;
mod pages;
mod playlists;
mod prs;
mod sources;
mod strings;
mod volume;
mod zones;
#[cfg(windows)]
mod win;

fn main() {
    #[cfg(windows)]
    win::run();
}
