/// Phase 4 smoke command: lets the Hello World screen prove it can reach Rust.
#[tauri::command]
fn backend_status() -> &'static str {
    "Rust backend ready"
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![backend_status])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backend_status_reports_ready() {
        assert_eq!(backend_status(), "Rust backend ready");
    }
}
