#[cfg(desktop)]
use tauri::Manager;

pub const APP_IDENTIFIER: &str = "com.fev30.finance";
pub const MIN_ZOOM_SCALE: f64 = 0.5;
pub const MAX_ZOOM_SCALE: f64 = 2.5;

#[must_use]
pub fn clamp_zoom_scale(scale: f64) -> f64 {
    if !scale.is_finite() {
        return 1.0;
    }
    scale.clamp(MIN_ZOOM_SCALE, MAX_ZOOM_SCALE)
}

#[tauri::command]
fn set_zoom_level(webview: tauri::Webview, scale: f64) -> Result<f64, String> {
    let clamped = clamp_zoom_scale(scale);
    #[cfg(desktop)]
    webview.set_zoom(clamped).map_err(|err| err.to_string())?;
    #[cfg(not(desktop))]
    let _ = &webview;
    Ok(clamped)
}

#[tauri::command]
fn toggle_fullscreen(window: tauri::WebviewWindow) -> Result<bool, String> {
    #[cfg(desktop)]
    {
        let next = !window.is_fullscreen().map_err(|err| err.to_string())?;
        window.set_fullscreen(next).map_err(|err| err.to_string())?;
        Ok(next)
    }
    #[cfg(not(desktop))]
    {
        let _ = &window;
        Ok(false)
    }
}

#[tauri::command]
fn exit_fullscreen(window: tauri::WebviewWindow) -> Result<bool, String> {
    #[cfg(desktop)]
    {
        if window.is_fullscreen().map_err(|err| err.to_string())? {
            window.set_fullscreen(false).map_err(|err| err.to_string())?;
            Ok(true)
        } else {
            Ok(false)
        }
    }
    #[cfg(not(desktop))]
    {
        let _ = &window;
        Ok(false)
    }
}

#[tauri::command]
fn toggle_maximize(window: tauri::WebviewWindow) -> Result<bool, String> {
    #[cfg(desktop)]
    {
        let is_max = window.is_maximized().map_err(|err| err.to_string())?;
        if is_max {
            window.unmaximize().map_err(|err| err.to_string())?;
        } else {
            window.maximize().map_err(|err| err.to_string())?;
        }
        Ok(!is_max)
    }
    #[cfg(not(desktop))]
    {
        let _ = &window;
        Ok(false)
    }
}

#[tauri::command]
fn minimize_window(window: tauri::WebviewWindow) -> Result<(), String> {
    #[cfg(desktop)]
    window.minimize().map_err(|err| err.to_string())?;
    #[cfg(not(desktop))]
    let _ = &window;
    Ok(())
}

#[tauri::command]
fn quit_app(app: tauri::AppHandle) {
    #[cfg(desktop)]
    app.exit(0);
    #[cfg(not(desktop))]
    let _ = app;
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopUpdateInfo {
    pub version: String,
    pub current_version: String,
    pub body: Option<String>,
    pub date: Option<String>,
}

#[tauri::command]
async fn check_for_update(app: tauri::AppHandle) -> Result<Option<DesktopUpdateInfo>, String> {
    #[cfg(desktop)]
    {
        use tauri_plugin_updater::UpdaterExt;

        let update = app
            .updater()
            .map_err(|err| err.to_string())?
            .check()
            .await
            .map_err(|err| err.to_string())?;

        Ok(update.map(|u| DesktopUpdateInfo {
            version: u.version,
            current_version: u.current_version,
            body: u.body,
            date: u.date.map(|d| d.to_string()),
        }))
    }
    #[cfg(not(desktop))]
    {
        let _ = app;
        Ok(None)
    }
}

#[tauri::command]
async fn install_update(app: tauri::AppHandle) -> Result<bool, String> {
    #[cfg(desktop)]
    {
        use tauri_plugin_updater::UpdaterExt;

        let Some(update) = app
            .updater()
            .map_err(|err| err.to_string())?
            .check()
            .await
            .map_err(|err| err.to_string())?
        else {
            return Ok(false);
        };

        update
            .download_and_install(|_chunk_len, _content_len| {}, || {})
            .await
            .map_err(|err| err.to_string())?;
        app.restart();
    }
    #[cfg(not(desktop))]
    {
        let _ = app;
        Ok(false)
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();
    #[cfg(desktop)]
    let builder = builder
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_window_state::Builder::default().build())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build());
    builder
        .invoke_handler(tauri::generate_handler![
            set_zoom_level,
            toggle_fullscreen,
            exit_fullscreen,
            toggle_maximize,
            minimize_window,
            quit_app,
            check_for_update,
            install_update
        ])
        .run(tauri::generate_context!())
        .expect("error while running Finance desktop application");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_identifier_matches_tauri_conf() {
        assert_eq!(APP_IDENTIFIER, "com.fev30.finance");
    }

    #[test]
    fn zoom_scale_clamps_to_safe_bounds() {
        assert!((clamp_zoom_scale(0.1) - MIN_ZOOM_SCALE).abs() < f64::EPSILON);
        assert!((clamp_zoom_scale(9.0) - MAX_ZOOM_SCALE).abs() < f64::EPSILON);
        assert!((clamp_zoom_scale(f64::NAN) - 1.0).abs() < f64::EPSILON);
        assert!((clamp_zoom_scale(1.2) - 1.2).abs() < f64::EPSILON);
    }

    #[test]
    fn desktop_update_info_serializes_camel_case() {
        let info = DesktopUpdateInfo {
            version: "0.3.0".to_string(),
            current_version: "0.2.0".to_string(),
            body: Some("Bug fixes".to_string()),
            date: None,
        };
        let json = serde_json::to_string(&info).expect("serialize DesktopUpdateInfo");
        assert!(json.contains("\"currentVersion\":\"0.2.0\""));
        assert!(json.contains("\"version\":\"0.3.0\""));
        assert!(json.contains("\"body\":\"Bug fixes\""));
    }
}
