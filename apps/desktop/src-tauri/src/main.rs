#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
fn main() {
    if !reservoir_desktop_lib::run_uninstall_if_requested() && !reservoir_desktop_lib::run_native_host_if_requested() {
        reservoir_desktop_lib::run();
    }
}
