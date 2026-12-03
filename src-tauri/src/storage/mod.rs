use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Mutex;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedRunSummary {
    pub id: i64,
    pub label: String,
    pub seed: u64,
    pub tick: u64,
    pub total_population: u64,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChronicleEntry {
    pub id: i64,
    pub seed: u64,
    pub tick: u64,
    pub body: String,
    pub created_at: String,
}

pub struct Storage {
    conn: Mutex<Connection>,
}

impl Storage {
    pub fn open(db_path: PathBuf) -> Result<Self, String> {
        if let Some(parent) = db_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let conn = Connection::open(db_path).map_err(|e| e.to_string())?;
        conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS saved_runs (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                label TEXT NOT NULL,
                seed INTEGER NOT NULL,
                tick INTEGER NOT NULL,
                total_population INTEGER NOT NULL,
                created_at TEXT DEFAULT CURRENT_TIMESTAMP
            );
            CREATE TABLE IF NOT EXISTS chronicles (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                seed INTEGER NOT NULL,
                tick INTEGER NOT NULL,
                body TEXT NOT NULL,
                created_at TEXT DEFAULT CURRENT_TIMESTAMP
            );
            ",
        )
        .map_err(|e| e.to_string())?;

        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub fn save_run(&self, label: &str, seed: u64, tick: u64, total_pop: u64) -> Result<i64, String> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO saved_runs (label, seed, tick, total_population) VALUES (?1, ?2, ?3, ?4)",
            params![label, seed as i64, tick as i64, total_pop as i64],
        )
        .map_err(|e| e.to_string())?;
        Ok(conn.last_insert_rowid())
    }

    pub fn list_runs(&self) -> Result<Vec<SavedRunSummary>, String> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn
            .prepare("SELECT id, label, seed, tick, total_population, created_at FROM saved_runs ORDER BY id DESC LIMIT 20")
            .map_err(|e| e.to_string())?;

        let rows = stmt
            .query_map([], |r| {
                Ok(SavedRunSummary {
                    id: r.get(0)?,
                    label: r.get(1)?,
                    seed: r.get::<_, i64>(2)? as u64,
                    tick: r.get::<_, i64>(3)? as u64,
                    total_population: r.get::<_, i64>(4)? as u64,
                    created_at: r.get(5)?,
                })
            })
            .map_err(|e| e.to_string())?;

        Ok(rows.filter_map(Result::ok).collect())
    }

    pub fn save_chronicle(&self, seed: u64, tick: u64, body: &str) -> Result<i64, String> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO chronicles (seed, tick, body) VALUES (?1, ?2, ?3)",
            params![seed as i64, tick as i64, body],
        )
        .map_err(|e| e.to_string())?;
        Ok(conn.last_insert_rowid())
    }

    pub fn list_chronicles(&self) -> Result<Vec<ChronicleEntry>, String> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn
            .prepare("SELECT id, seed, tick, body, created_at FROM chronicles ORDER BY id DESC LIMIT 25")
            .map_err(|e| e.to_string())?;

        let rows = stmt
            .query_map([], |r| {
                Ok(ChronicleEntry {
                    id: r.get(0)?,
                    seed: r.get::<_, i64>(1)? as u64,
                    tick: r.get::<_, i64>(2)? as u64,
                    body: r.get(3)?,
                    created_at: r.get(4)?,
                })
            })
            .map_err(|e| e.to_string())?;

        Ok(rows.filter_map(Result::ok).collect())
    }
}
