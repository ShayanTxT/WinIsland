#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod config;
mod math;
mod renderer;
mod services;
mod state;

use std::path::PathBuf;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if let Some(pos) = args.iter().position(|a| a == "--smoke-render") {
        let dir = args
            .get(pos + 1)
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("smoke_out"));
        std::process::exit(app::run_smoke_render(&dir));
    }
    if args.iter().any(|a| a == "--quit") {
        let _ = services::ipc::signal_existing_instance("quit");
        return;
    }
    if services::ipc::signal_existing_instance("toggle") {
        return;
    }
    std::process::exit(app::run_live());
}
