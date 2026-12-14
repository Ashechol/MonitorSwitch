#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if let Some(code) = monitorswitch_lib::try_run_headless_cli(&args) {
        std::process::exit(code);
    }
    monitorswitch_lib::run();
}
