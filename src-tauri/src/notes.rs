use std::{
  fs,
  io,
  path::PathBuf,
};

use chrono::{DateTime, Utc};
use rusqlite::{Connection, params};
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

#[derive(Debug, Clone, Serialize, Deserialize)]
struct NotesFile {
  notes: Vec<Note>,
}

pub struct NoteStore {
  conn: Connection,
}

impl NoteStore {
  pub fn load(db_path: PathBuf, json_path: PathBuf) -> io::Result<Self> {
    if let Some(parent) = db_path.parent() {
      fs::create_dir_all(parent)?;
    }

    let db_exists = db_path.exists();
    let conn = Connection::open(&db_path).map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;

    conn.execute_batch(
      "CREATE TABLE IF NOT EXISTS notes (
        id TEXT PRIMARY KEY,
        title TEXT NOT NULL,
        content TEXT NOT NULL,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL
      );
      CREATE INDEX IF NOT EXISTS idx_notes_updated_at ON notes(updated_at);",
    ).map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;

    let store = Self { conn };

    if !db_exists && json_path.exists() {
      if let Err(e) = store.migrate_from_json(&json_path) {
        eprintln!("Migration from JSON failed: {}", e);
      }
    }

    Ok(store)
  }

  fn migrate_from_json(&self, json_path: &PathBuf) -> io::Result<()> {
    let raw = fs::read_to_string(json_path)?;
    let file: NotesFile = serde_json::from_str(&raw).unwrap_or(NotesFile { notes: Vec::new() });

    for note in file.notes {
      self.insert_note(&note)?;
    }

    Ok(())
  }

  fn insert_note(&self, note: &Note) -> io::Result<()> {
    self.conn.execute(
      "INSERT OR REPLACE INTO notes (id, title, content, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5)",
      params![
        note.id,
        note.title,
        note.content,
        note.created_at.to_rfc3339(),
        note.updated_at.to_rfc3339(),
      ],
    ).map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;
    Ok(())
  }

  pub fn list(&self) -> Vec<Note> {
    let mut stmt = self.conn
      .prepare("SELECT id, title, content, created_at, updated_at FROM notes ORDER BY updated_at DESC")
      .unwrap();

    let notes = stmt.query_map([], |row| {
      Ok(Note {
        id: row.get(0)?,
        title: row.get(1)?,
        content: row.get(2)?,
        created_at: parse_datetime(&row.get::<_, String>(3)?),
        updated_at: parse_datetime(&row.get::<_, String>(4)?),
      })
    }).unwrap();

    notes.filter_map(|n| n.ok()).collect()
  }

  pub fn search(&self, query: &str) -> Vec<Note> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
      return self.list();
    }

    let pattern = format!("%{}%", q);
    let mut stmt = self.conn
      .prepare(
        "SELECT id, title, content, created_at, updated_at FROM notes \
         WHERE LOWER(title) LIKE ?1 OR LOWER(content) LIKE ?1 \
         ORDER BY updated_at DESC"
      )
      .unwrap();

    let notes = stmt.query_map([&pattern], |row| {
      Ok(Note {
        id: row.get(0)?,
        title: row.get(1)?,
        content: row.get(2)?,
        created_at: parse_datetime(&row.get::<_, String>(3)?),
        updated_at: parse_datetime(&row.get::<_, String>(4)?),
      })
    }).unwrap();

    notes.filter_map(|n| n.ok()).collect()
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

    self.insert_note(&note)?;
    Ok(note)
  }

  pub fn update(&mut self, id: &str, title: Option<String>, content: String) -> io::Result<Note> {
    let now = Utc::now();
    let next_title = normalize_title(title, &content);

    let rows = self.conn.execute(
      "UPDATE notes SET title = ?1, content = ?2, updated_at = ?3 WHERE id = ?4",
      params![
        next_title,
        content,
        now.to_rfc3339(),
        id,
      ],
    ).map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;

    if rows == 0 {
      return Err(io::Error::new(io::ErrorKind::NotFound, "note not found"));
    }

    let note = self.get_by_id(id)?
      .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "note not found"))?;

    Ok(note)
  }

  pub fn delete(&mut self, id: &str) -> io::Result<bool> {
    let rows = self.conn.execute(
      "DELETE FROM notes WHERE id = ?1",
      params![id],
    ).map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;

    Ok(rows > 0)
  }

  fn get_by_id(&self, id: &str) -> io::Result<Option<Note>> {
    let mut stmt = self.conn
      .prepare("SELECT id, title, content, created_at, updated_at FROM notes WHERE id = ?1")
      .map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;

    let note = stmt.query_row(params![id], |row| {
      Ok(Note {
        id: row.get(0)?,
        title: row.get(1)?,
        content: row.get(2)?,
        created_at: parse_datetime(&row.get::<_, String>(3)?),
        updated_at: parse_datetime(&row.get::<_, String>(4)?),
      })
    });

    match note {
      Ok(n) => Ok(Some(n)),
      Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
      Err(e) => Err(io::Error::new(io::ErrorKind::Other, e)),
    }
  }
}

fn parse_datetime(s: &str) -> DateTime<Utc> {
  DateTime::parse_from_rfc3339(s)
    .map(|dt| dt.with_timezone(&Utc))
    .unwrap_or_else(|_| Utc::now())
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
