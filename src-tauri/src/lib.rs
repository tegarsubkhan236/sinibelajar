mod actors;
mod anime;
mod caption;
mod cast;
mod claude;
mod combine;
mod commands;
mod export;
mod fish;
mod jobs;
mod kids;
mod learn;
mod model;
mod narration;
mod pipeline;
mod process;
mod render;
mod scenes;
mod secrets;
mod settings;
mod song;
mod stats;
mod store;
mod styles;
#[cfg(test)]
mod testserver;
mod thumbnail;
mod tts;
mod upload;
mod youtube;

use commands::AppState;
use std::path::PathBuf;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            app.manage(AppState {
                store: store::Store::new(data_dir.join("library")),
                jobs: jobs::Jobs::default(),
                settings_path: data_dir.join("settings.json"),
                renderer_dir: PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("..")
                    .join("renderer"),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_workspaces,
            commands::save_workspace,
            commands::delete_workspace,
            commands::list_projects,
            commands::create_project,
            commands::delete_project,
            commands::get_project,
            commands::run_step,
            commands::cancel_job,
            commands::get_settings,
            commands::save_settings,
            commands::check_tools,
            commands::list_voices,
            commands::save_caption,
            commands::save_upload_options,
            commands::set_project_audience,
            commands::upload_song,
            commands::save_song_timing,
            commands::list_channel_videos,
            commands::get_learning,
            commands::export_package,
            commands::refresh_channel_videos,
            commands::get_youtube_status,
            commands::save_youtube_client,
            commands::connect_youtube,
            commands::disconnect_youtube,
            commands::list_actors,
            commands::save_actor,
            commands::delete_actor,
            commands::redraw_actor,
            commands::upload_actor_picture,
            commands::set_thumbnail_text,
            commands::redesign_thumbnail,
            commands::upload_thumbnail,
            commands::remove_own_thumbnail,
            commands::set_cast_role,
            commands::set_narration_style,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
