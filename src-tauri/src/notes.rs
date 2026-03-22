use std::{
  fs,
  io,
  path::{Path, PathBuf},
};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Note {
  pub id: String,
  pub title: String,
  pub content: String,
  pub created_at: DateTime<Utc>,
  pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct NotesFile {
  notes: Vec<Note>,
}

pub struct NoteStore {
  storage_path: PathBuf,
  notes: Vec<Note>,
}

impl NoteStore {
  pub fn load(storage_path: PathBuf) -> io::Result<Self> {
    if let Some(parent) = storage_path.parent() {
      fs::create_dir_all(parent)?;
    }

    let notes = match fs::read_to_string(&storage_path) {
      Ok(raw) => match serde_json::from_str::<NotesFile>(&raw) {
        Ok(file) => file.notes,
        Err(_) => Vec::new(),
      },
      Err(err) if err.kind() == io::ErrorKind::NotFound => Vec::new(),
      Err(err) => return Err(err),
    };

    Ok(Self { storage_path, notes })
  }

  pub fn list(&self) -> Vec<Note> {
    let mut notes = self.notes.clone();
    notes.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    notes
  }

  pub fn search(&self, query: &str) -> Vec<Note> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
      return self.list();
    }

    let mut notes: Vec<Note> = self
      .notes
      .iter()
      .cloned()
      .filter(|n| {
        n.title.to_lowercase().contains(&q) || n.content.to_lowercase().contains(&q)
      })
      .collect();
    notes.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    notes
  }

  pub fn create(&mut self, title: Option<String>, content: Option<String>) -> io::Result<Note> {
    let now = Utc::now();
    let content = content.unwrap_or_default();
    let title = normalize_title(title, &content);

    let note = Note {
      id: Uuid::new_v4().to_string(),
      title,
      content,
      created_at: now,
      updated_at: now,
    };

    self.notes.push(note.clone());
    self.save()?;
    Ok(note)
  }

  pub fn update(&mut self, id: &str, title: Option<String>, content: String) -> io::Result<Note> {
    let now = Utc::now();
    let idx = self
      .notes
      .iter()
      .position(|n| n.id == id)
      .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "note not found"))?;

    let next_title = normalize_title(title, &content);
    self.notes[idx].title = next_title;
    self.notes[idx].content = content;
    self.notes[idx].updated_at = now;

    let note = self.notes[idx].clone();
    self.save()?;
    Ok(note)
  }

  pub fn delete(&mut self, id: &str) -> io::Result<bool> {
    let before = self.notes.len();
    self.notes.retain(|n| n.id != id);
    let deleted = self.notes.len() != before;
    if deleted {
      self.save()?;
    }
    Ok(deleted)
  }

  fn save(&self) -> io::Result<()> {
    let file = NotesFile {
      notes: self.notes.clone(),
    };
    let raw = serde_json::to_string_pretty(&file).unwrap_or_else(|_| "{\"notes\":[]}".into());
    atomic_write(&self.storage_path, raw.as_bytes())
  }
}

fn normalize_title(explicit: Option<String>, content: &str) -> String {
  let t = explicit.unwrap_or_default();
  let t = t.trim();
  if !t.is_empty() {
    return t.to_string();
  }

  let first_line = content.lines().next().unwrap_or("").trim();
  if first_line.is_empty() {
    "Untitled".to_string()
  } else {
    first_line.chars().take(80).collect()
  }
}

fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
  if let Some(parent) = path.parent() {
    fs::create_dir_all(parent)?;
  }

  let tmp_path = path.with_extension("tmp");
  fs::write(&tmp_path, bytes)?;

  if path.exists() {
    let _ = fs::remove_file(path);
  }
  fs::rename(tmp_path, path)?;
  Ok(())
}

