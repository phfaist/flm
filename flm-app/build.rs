//! Tauri's build step: reads `tauri.conf.json` and the icons, for the macro
//! `tauri::generate_context!`.

fn main() {
    tauri_build::build();
}
