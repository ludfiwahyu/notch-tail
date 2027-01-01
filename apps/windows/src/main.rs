//! Notch Tail untuk Windows: notch di tengah atas layar yang menampilkan lagu dan liriknya.

// Tanpa jendela konsol, kecuali saat dikembangkan.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod components;
mod features;
mod notch;
mod settings;
mod utils;

fn main() -> windows::core::Result<()> {
    app::run()
}
