pub const APP_IDENTIFIER: &str = "com.30fev.finance";

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .run(tauri::generate_context!())
        .expect("error while running Finance desktop application");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_identifier_matches_tauri_conf() {
        assert_eq!(APP_IDENTIFIER, "com.30fev.finance");
    }
}
