use std::{
  fs,
  io,
  path::PathBuf,
};

use chrono::{DateTime, Utc};
use rusqlite::{Connection, OptionalExtension, Result as SqliteResult};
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
  _db_path: PathBuf,
  json_path: PathBuf,
  conn: Connection,
}

impl NoteStore {
  pub fn load(db_path: PathBuf, json_path: PathBuf) -> io::Result<Self> {
    if let Some(parent) = db_path.parent() {
      fs::create_dir_all(parent)?;
    }

    let conn = Connection::open(&db_path)
      .map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;

    let mut store = Self {
      _db_path: db_path,
      json_path,
      conn,
    };

    store.init_schema()
      .map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;

    store.migrate_from_json()
      .map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;

    Ok(store)
  }

  fn init_schema(&mut self) -> SqliteResult<()> {
    self.conn.execute(
      "CREATE TABLE IF NOT EXISTS notes (
        id TEXT PRIMARY KEY,
        title TEXT NOT NULL,
        content TEXT NOT NULL,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL
      )",
      [],
    )?;

    self.conn.execute(
      "CREATE INDEX IF NOT EXISTS idx_notes_updated_at ON notes(updated_at DESC)",
      [],
    )?;

    self.conn.execute(
      "CREATE TABLE IF NOT EXISTS schema_migrations (
        id INTEGER PRIMARY KEY CHECK (id = 1),
        json_migrated BOOLEAN NOT NULL DEFAULT 0
      )",
      [],
    )?;

    self.conn.execute(
      "INSERT OR IGNORE INTO schema_migrations (id, json_migrated) VALUES (1, 0)",
      [],
    )?;

    Ok(())
  }

  fn migrate_from_json(&mut self) -> SqliteResult<()> {
    let json_migrated: bool = self.conn
      .query_row(
        "SELECT json_migrated FROM schema_migrations WHERE id = 1",
        [],
        |row| row.get(0),
      )?;

    if json_migrated {
      return Ok(());
    }

    if !self.json_path.exists() {
      self.conn.execute(
        "UPDATE schema_migrations SET json_migrated = 1 WHERE id = 1",
        [],
      )?;
      return Ok(());
    }

    let raw = match fs::read_to_string(&self.json_path) {
      Ok(content) => content,
      Err(_) => {
        self.conn.execute(
          "UPDATE schema_migrations SET json_migrated = 1 WHERE id = 1",
          [],
        )?;
        return Ok(());
      }
    };

    let notes_file: NotesFile = match serde_json::from_str(&raw) {
      Ok(file) => file,
      Err(_) => {
        self.conn.execute(
          "UPDATE schema_migrations SET json_migrated = 1 WHERE id = 1",
          [],
        )?;
        return Ok(());
      }
    };

    let tx = self.conn.transaction()?;
    for note in notes_file.notes {
      tx.execute(
        "INSERT OR REPLACE INTO notes (id, title, content, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        [
          &note.id,
          &note.title,
          &note.content,
          &note.created_at.to_rfc3339(),
          &note.updated_at.to_rfc3339(),
        ],
      )?;
    }
    tx.commit()?;

    self.conn.execute(
      "UPDATE schema_migrations SET json_migrated = 1 WHERE id = 1",
      [],
    )?;

    Ok(())
  }

  pub fn list(&self) -> Vec<Note> {
    let mut stmt = match self.conn.prepare(
      "SELECT id, title, content, created_at, updated_at FROM notes ORDER BY updated_at DESC"
    ) {
      Ok(stmt) => stmt,
      Err(_) => return Vec::new(),
    };

    let notes = stmt.query_map([], |row| {
      let created_at_str: String = row.get(3)?;
      let updated_at_str: String = row.get(4)?;

      Ok(Note {
        id: row.get(0)?,
        title: row.get(1)?,
        content: row.get(2)?,
        created_at: DateTime::parse_from_rfc3339(&created_at_str)
          .map(|dt| dt.with_timezone(&Utc))
          .unwrap_or_else(|_| Utc::now()),
        updated_at: DateTime::parse_from_rfc3339(&updated_at_str)
          .map(|dt| dt.with_timezone(&Utc))
          .unwrap_or_else(|_| Utc::now()),
      })
    });

    match notes {
      Ok(iter) => iter.filter_map(Result::ok).collect(),
      Err(_) => Vec::new(),
    }
  }

  pub fn search(&self, query: &str) -> Vec<Note> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
      return self.list();
    }

    let pattern = format!("%{}%", q);
    let mut stmt = match self.conn.prepare(
      "SELECT id, title, content, created_at, updated_at FROM notes
       WHERE LOWER(title) LIKE ?1 OR LOWER(content) LIKE ?1
       ORDER BY updated_at DESC"
    ) {
      Ok(stmt) => stmt,
      Err(_) => return Vec::new(),
    };

    let notes = stmt.query_map([&pattern], |row| {
      let created_at_str: String = row.get(3)?;
      let updated_at_str: String = row.get(4)?;

      Ok(Note {
        id: row.get(0)?,
        title: row.get(1)?,
        content: row.get(2)?,
        created_at: DateTime::parse_from_rfc3339(&created_at_str)
          .map(|dt| dt.with_timezone(&Utc))
          .unwrap_or_else(|_| Utc::now()),
        updated_at: DateTime::parse_from_rfc3339(&updated_at_str)
          .map(|dt| dt.with_timezone(&Utc))
          .unwrap_or_else(|_| Utc::now()),
      })
    });

    match notes {
      Ok(iter) => iter.filter_map(Result::ok).collect(),
      Err(_) => Vec::new(),
    }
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

    self.conn
      .execute(
        "INSERT INTO notes (id, title, content, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        [
          &note.id,
          &note.title,
          &note.content,
          &note.created_at.to_rfc3339(),
          &note.updated_at.to_rfc3339(),
        ],
      )
      .map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;

    Ok(note)
  }

  pub fn update(&mut self, id: &str, title: Option<String>, content: String) -> io::Result<Note> {
    let now = Utc::now();
    let next_title = normalize_title(title, &content);

    let existing: Option<Note> = self.conn
      .query_row(
        "SELECT id, title, content, created_at, updated_at FROM notes WHERE id = ?1",
        [id],
        |row| {
          let created_at_str: String = row.get(3)?;
          let updated_at_str: String = row.get(4)?;

          Ok(Note {
            id: row.get(0)?,
            title: row.get(1)?,
            content: row.get(2)?,
            created_at: DateTime::parse_from_rfc3339(&created_at_str)
              .map(|dt| dt.with_timezone(&Utc))
              .unwrap_or_else(|_| Utc::now()),
            updated_at: DateTime::parse_from_rfc3339(&updated_at_str)
              .map(|dt| dt.with_timezone(&Utc))
              .unwrap_or_else(|_| Utc::now()),
          })
        },
      )
      .optional()
      .map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;

    let note = match existing {
      Some(mut n) => {
        n.title = next_title;
        n.content = content;
        n.updated_at = now;

        self.conn
          .execute(
            "UPDATE notes SET title = ?1, content = ?2, updated_at = ?3 WHERE id = ?4",
            [&n.title, &n.content, &n.updated_at.to_rfc3339(), &n.id],
          )
          .map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;

        n
      }
      None => {
        return Err(io::Error::new(io::ErrorKind::NotFound, "note not found"));
      }
    };

    Ok(note)
  }

  pub fn delete(&mut self, id: &str) -> io::Result<bool> {
    let rows_affected = self.conn
      .execute("DELETE FROM notes WHERE id = ?1", [id])
      .map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;

    Ok(rows_affected > 0)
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
