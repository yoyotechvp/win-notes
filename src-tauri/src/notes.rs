use std::{
  fs,
  io,
  path::{Path, PathBuf},
};

use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, OptionalExtension, Row};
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

impl Note {
  fn from_row(row: &Row) -> rusqlite::Result<Self> {
    let created_at_str: String = row.get(3)?;
    let updated_at_str: String = row.get(4)?;
    
    let created_at = DateTime::parse_from_rfc3339(&created_at_str)
      .map(|dt| dt.with_timezone(&Utc))
      .map_err(|e| rusqlite::Error::FromSqlConversionFailure(3, rusqlite::types::Type::Text, Box::new(e)))?;
    
    let updated_at = DateTime::parse_from_rfc3339(&updated_at_str)
      .map(|dt| dt.with_timezone(&Utc))
      .map_err(|e| rusqlite::Error::FromSqlConversionFailure(4, rusqlite::types::Type::Text, Box::new(e)))?;

    Ok(Self {
      id: row.get(0)?,
      title: row.get(1)?,
      content: row.get(2)?,
      created_at,
      updated_at,
    })
  }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct NotesFile {
  notes: Vec<Note>,
}

pub struct NoteStore {
  conn: Connection,
}

impl NoteStore {
  pub fn load(db_path: PathBuf) -> io::Result<Self> {
    if let Some(parent) = db_path.parent() {
      fs::create_dir_all(parent)?;
    }

    let conn = Connection::open(&db_path)
      .map_err(|e| io::Error::new(io::ErrorKind::Other, format!("sqlite open failed: {}", e)))?;

    conn
      .execute(
        "CREATE TABLE IF NOT EXISTS notes (
          id TEXT PRIMARY KEY,
          title TEXT NOT NULL,
          content TEXT NOT NULL,
          created_at TEXT NOT NULL,
          updated_at TEXT NOT NULL
        )",
        [],
      )
      .map_err(|e| io::Error::new(io::ErrorKind::Other, format!("create table failed: {}", e)))?;

    Ok(Self { conn })
  }

  pub fn list(&self) -> Vec<Note> {
    let mut stmt = match self.conn.prepare(
      "SELECT id, title, content, created_at, updated_at FROM notes ORDER BY updated_at DESC",
    ) {
      Ok(stmt) => stmt,
      Err(_) => return Vec::new(),
    };

    stmt
      .query_map([], Note::from_row)
      .map(|rows| rows.flatten().collect())
      .unwrap_or_default()
  }

  pub fn search(&self, query: &str) -> Vec<Note> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
      return self.list();
    }

    let like_query = format!("%{}%", q);
    let mut stmt = match self.conn.prepare(
      "SELECT id, title, content, created_at, updated_at FROM notes 
       WHERE LOWER(title) LIKE ? OR LOWER(content) LIKE ? 
       ORDER BY updated_at DESC",
    ) {
      Ok(stmt) => stmt,
      Err(_) => return Vec::new(),
    };

    stmt
      .query_map(params![like_query, like_query], Note::from_row)
      .map(|rows| rows.flatten().collect())
      .unwrap_or_default()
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

    self
      .conn
      .execute(
        "INSERT INTO notes (id, title, content, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
          note.id,
          note.title,
          note.content,
          note.created_at.to_rfc3339(),
          note.updated_at.to_rfc3339()
        ],
      )
      .map_err(|e| io::Error::new(io::ErrorKind::Other, format!("insert failed: {}", e)))?;

    Ok(note)
  }

  pub fn update(&mut self, id: &str, title: Option<String>, content: String) -> io::Result<Note> {
    let now = Utc::now();
    let next_title = normalize_title(title, &content);

    let exists = self
      .conn
      .query_row("SELECT 1 FROM notes WHERE id = ?1", params![id], |_| Ok(()))
      .optional()
      .map_err(|e| io::Error::new(io::ErrorKind::Other, format!("query failed: {}", e)))?;

    if exists.is_none() {
      return Err(io::Error::new(io::ErrorKind::NotFound, "note not found"));
    }

    self
      .conn
      .execute(
        "UPDATE notes SET title = ?1, content = ?2, updated_at = ?3 WHERE id = ?4",
        params![next_title, content, now.to_rfc3339(), id],
      )
      .map_err(|e| io::Error::new(io::ErrorKind::Other, format!("update failed: {}", e)))?;

    Ok(Note {
      id: id.to_string(),
      title: next_title,
      content,
      created_at: now,
      updated_at: now,
    })
  }

  pub fn delete(&mut self, id: &str) -> io::Result<bool> {
    let changes = self
      .conn
      .execute("DELETE FROM notes WHERE id = ?1", params![id])
      .map_err(|e| io::Error::new(io::ErrorKind::Other, format!("delete failed: {}", e)))?;

    Ok(changes > 0)
  }

  pub fn import_notes(&mut self, notes: Vec<Note>) -> io::Result<()> {
    for note in notes {
      let exists = self
        .conn
        .query_row("SELECT 1 FROM notes WHERE id = ?1", params![note.id], |_| Ok(()))
        .optional()
        .map_err(|e| io::Error::new(io::ErrorKind::Other, format!("query failed: {}", e)))?;

      if exists.is_none() {
        self
          .conn
          .execute(
            "INSERT INTO notes (id, title, content, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
              note.id,
              note.title,
              note.content,
              note.created_at.to_rfc3339(),
              note.updated_at.to_rfc3339()
            ],
          )
          .map_err(|e| io::Error::new(io::ErrorKind::Other, format!("import failed: {}", e)))?;
      }
    }
    Ok(())
  }
}

pub fn read_json_notes(json_path: &Path) -> io::Result<Vec<Note>> {
  match fs::read_to_string(json_path) {
    Ok(raw) => match serde_json::from_str::<NotesFile>(&raw) {
      Ok(file) => Ok(file.notes),
      Err(_) => Ok(Vec::new()),
    },
    Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
    Err(err) => Err(err),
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
