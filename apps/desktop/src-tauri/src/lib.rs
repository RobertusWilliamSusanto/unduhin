mod app_updater;
mod doc_converter;
mod doc_tools;
mod downloader;
mod engine;
mod image_converter;
mod media_converter;
mod validator;

use app_updater::{run_check_app_update, run_open_release_url, AppUpdateInfo};
use doc_converter::{
    detect_doc_bridge_status, run_convert_document, DocBridgeStatus, DocConvertRequest,
    DocConvertResult,
};
use doc_tools::{
    run_inspect_document_files, run_merge_and_split_documents, DocumentInspectItem, DocumentMode,
    MergeSplitRequest, MergeSplitResult,
};

use downloader::{cancel_active_download, run_download, DownloadFormat, DownloadState};
use engine::{
    check_for_engine_updates, get_engine_status, update_all_engines, EngineScope, EngineStatus,
    EngineUpdateCheck, EngineUpdateState,
};
use image_converter::{
    run_convert_images, run_prepare_pdf_export_dir, run_read_pdf_bytes, run_save_rendered_pdf_page,
    ImageOutputFormat,
};
use media_converter::{
    cancel_active_media_convert, inspect_local_files_info, inspect_media_file_info,
    run_media_convert, LocalFileInfo, MediaConvertState, MediaFileInfo, MediaOutputFormat,
};
use tauri::{AppHandle, State};

#[tauri::command]
fn check_engine_status(app: AppHandle) -> Result<EngineStatus, String> {
    get_engine_status(&app)
}

#[tauri::command]
async fn check_engine_updates(app: AppHandle) -> Result<EngineUpdateCheck, String> {
    check_for_engine_updates(&app).await
}

#[tauri::command]
async fn update_engines(
    app: AppHandle,
    state: State<'_, EngineUpdateState>,
    scope: Option<EngineScope>,
) -> Result<EngineStatus, String> {
    update_all_engines(&app, &state, scope.unwrap_or(EngineScope::Youtube)).await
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

#[tauri::command]
fn inspect_local_files(paths: Vec<String>) -> Result<Vec<LocalFileInfo>, String> {
    inspect_local_files_info(paths)
}

#[tauri::command]
async fn inspect_media_file(app: AppHandle, path: String) -> Result<MediaFileInfo, String> {
    inspect_media_file_info(&app, path).await
}

#[tauri::command]
async fn start_media_convert(
    app: AppHandle,
    state: State<'_, MediaConvertState>,
    input_path: String,
    format: MediaOutputFormat,
) -> Result<String, String> {
    run_media_convert(&app, &state, input_path, format).await
}

#[tauri::command]
async fn cancel_media_convert(state: State<'_, MediaConvertState>) -> Result<bool, String> {
    cancel_active_media_convert(&state).await
}

#[tauri::command]
async fn convert_images(
    app: AppHandle,
    input_paths: Vec<String>,
    format: ImageOutputFormat,
) -> Result<Vec<String>, String> {
    run_convert_images(&app, input_paths, format).await
}

#[tauri::command]
async fn read_pdf_bytes(path: String) -> Result<Vec<u8>, String> {
    run_read_pdf_bytes(path).await
}

#[tauri::command]
async fn prepare_pdf_export_dir(
    app: AppHandle,
    pdf_path: String,
    page_count: u32,
) -> Result<String, String> {
    run_prepare_pdf_export_dir(&app, pdf_path, page_count).await
}

#[tauri::command]
async fn save_rendered_pdf_page(
    app: AppHandle,
    export_dir: String,
    page_number: u32,
    format: String,
    data: Vec<u8>,
) -> Result<String, String> {
    run_save_rendered_pdf_page(&app, export_dir, page_number, format, data).await
}

#[tauri::command]
async fn inspect_document_files(
    paths: Vec<String>,
    expected_mode: Option<DocumentMode>,
) -> Result<Vec<DocumentInspectItem>, String> {
    run_inspect_document_files(paths, expected_mode).await
}

#[tauri::command]
async fn merge_and_split_documents(
    app: AppHandle,
    request: MergeSplitRequest,
) -> Result<MergeSplitResult, String> {
    run_merge_and_split_documents(&app, request).await
}

#[tauri::command]
async fn check_app_update() -> Result<AppUpdateInfo, String> {
    run_check_app_update().await
}

#[tauri::command]
fn open_release_url(url: String) -> Result<(), String> {
    run_open_release_url(url)
}

#[tauri::command]
fn check_doc_bridge_status() -> DocBridgeStatus {
    detect_doc_bridge_status()
}

#[tauri::command]
async fn convert_document(
    app: AppHandle,
    request: DocConvertRequest,
) -> Result<DocConvertResult, String> {
    run_convert_document(&app, request).await
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(DownloadState::default())
        .manage(EngineUpdateState::default())
        .manage(MediaConvertState::default())
        .invoke_handler(tauri::generate_handler![
            check_engine_status,
            check_engine_updates,
            update_engines,
            start_download,
            cancel_download,
            inspect_local_files,
            inspect_media_file,
            start_media_convert,
            cancel_media_convert,
            convert_images,
            read_pdf_bytes,
            prepare_pdf_export_dir,
            save_rendered_pdf_page,
            inspect_document_files,
            merge_and_split_documents,
            check_app_update,
            open_release_url,
            check_doc_bridge_status,
            convert_document
        ])
        .run(tauri::generate_context!())
        .expect("Gagal menjalankan aplikasi unduhin");
}
