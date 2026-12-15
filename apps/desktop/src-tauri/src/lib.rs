mod downloader;
mod engine;
mod validator;

use downloader::{cancel_active_download, run_download, DownloadFormat, DownloadState};
use engine::{get_engine_status, update_all_engines, EngineStatus, EngineUpdateState};
use tauri::{AppHandle, State};

#[tauri::command]
fn check_engine_status(app: AppHandle) -> Result<EngineStatus, String> {
    get_engine_status(&app)
}

#[tauri::command]
async fn update_engines(
    app: AppHandle,
    state: State<'_, EngineUpdateState>,
) -> Result<EngineStatus, String> {
    update_all_engines(&app, &state).await
}

#[tauri::command]
async fn start_download(
    app: AppHandle,
    state: State<'_, DownloadState>,
    url: String,
    format: DownloadFormat,
) -> Result<String, String> {
    run_download(&app, &state, url, format).await
}

#[tauri::command]
async fn cancel_download(state: State<'_, DownloadState>) -> Result<bool, String> {
    cancel_active_download(&state).await
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(DownloadState::default())
        .manage(EngineUpdateState::default())
        .invoke_handler(tauri::generate_handler![
            check_engine_status,
            update_engines,
            start_download,
            cancel_download
        ])
        .run(tauri::generate_context!())
        .expect("Gagal menjalankan aplikasi unduhin");
}
