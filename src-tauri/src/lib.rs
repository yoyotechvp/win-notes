mod notes;

use std::{path::PathBuf, sync::Mutex};

use notes::{Note, NoteStore};
use tauri::Manager;

struct AppState {
  store: Mutex<NoteStore>,
}

#[tauri::command]
fn list_notes(state: tauri::State<'_, AppState>) -> Result<Vec<Note>, String> {
  let store = state.store.lock().map_err(|_| "lock poisoned")?;
  Ok(store.list())
}

#[tauri::command]
fn search_notes(state: tauri::State<'_, AppState>, query: String) -> Result<Vec<Note>, String> {
  let store = state.store.lock().map_err(|_| "lock poisoned")?;
  Ok(store.search(&query))
}

#[tauri::command]
fn create_note(
  state: tauri::State<'_, AppState>,
  title: Option<String>,
  content: Option<String>,
) -> Result<Note, String> {
  let mut store = state.store.lock().map_err(|_| "lock poisoned")?;
  store
    .create(title, content)
    .map_err(|e| format!("create failed: {}", e))
}

#[tauri::command]
fn update_note(
  state: tauri::State<'_, AppState>,
  id: String,
  title: Option<String>,
  content: String,
) -> Result<Note, String> {
  let mut store = state.store.lock().map_err(|_| "lock poisoned")?;
  store
    .update(&id, title, content)
    .map_err(|e| format!("update failed: {}", e))
}

#[tauri::command]
fn delete_note(state: tauri::State<'_, AppState>, id: String) -> Result<bool, String> {
  let mut store = state.store.lock().map_err(|_| "lock poisoned")?;
  store
    .delete(&id)
    .map_err(|e| format!("delete failed: {}", e))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
  tauri::Builder::default()
    .setup(|app| {
      if cfg!(debug_assertions) {
        app.handle().plugin(
          tauri_plugin_log::Builder::default()
            .level(log::LevelFilter::Info)
            .build(),
        )?;
      }

      let db_path = notes_db_path(app.handle())?;
      let mut store = NoteStore::load(db_path.clone()).map_err(tauri::Error::Io)?;
      
      // 迁移旧数据
      let json_path = notes_json_path(app.handle())?;
      if json_path.exists() {
        match notes::read_json_notes(&json_path) {
          Ok(old_notes) => {
            if !old_notes.is_empty() {
              if let Err(e) = store.import_notes(old_notes) {
                eprintln!("Failed to import old notes: {}", e);
              }
            }
          }
          Err(e) => {
            eprintln!("Failed to read old notes: {}", e);
          }
        }
      }

      app.manage(AppState {
        store: Mutex::new(store),
      });
      Ok(())
    })
    .invoke_handler(tauri::generate_handler![
      list_notes,
      search_notes,
      create_note,
      update_note,
      delete_note
    ])
    .run(tauri::generate_context!())
    .expect("error while running tauri application");
}

fn notes_db_path(app: &tauri::AppHandle) -> Result<PathBuf, tauri::Error> {
  let dir = app.path().app_data_dir()?;
  Ok(dir.join("notes.db"))
}

fn notes_json_path(app: &tauri::AppHandle) -> Result<PathBuf, tauri::Error> {
  let dir = app.path().app_data_dir()?;
  Ok(dir.join("notes.json"))
}
