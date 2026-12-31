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

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![set_zoom_level, toggle_fullscreen])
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
}
