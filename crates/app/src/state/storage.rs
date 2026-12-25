use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use gpui_kit::Global;
use pulse_core::{HttpError, HttpRequestSpec, HttpResponseData, KeyValueRow};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::{Row, SqlitePool};
use tokio::runtime::Handle;
use uuid::Uuid;

use super::request_tab::BodyMode;

pub const HISTORY_PAGE_SIZE: usize = 100;

pub type StorageResult<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequestDraft {
    pub spec: HttpRequestSpec,
    pub body_mode: BodyMode,
    pub raw_body: String,
    pub form_fields: Vec<KeyValueRow>,
}

impl RequestDraft {
    pub fn from_spec(spec: HttpRequestSpec) -> Self {
        use pulse_core::{RawBodyKind, RequestBody};
        let (body_mode, raw_body, form_fields) = match &spec.body {
            RequestBody::None => (BodyMode::None, String::new(), vec![]),
            RequestBody::Raw { kind, content } => {
                let mode = match kind {
                    RawBodyKind::Json => BodyMode::Json,
                    RawBodyKind::Xml => BodyMode::Xml,
                    RawBodyKind::Html => BodyMode::Html,
                    RawBodyKind::Text => BodyMode::Text,
                };
                (mode, content.clone(), vec![])
            }
            RequestBody::FormUrlEncoded { fields } => {
                (BodyMode::FormUrlEncoded, String::new(), fields.clone())
            }
        };
        Self {
            spec,
            body_mode,
            raw_body,
            form_fields,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TabSnapshot {
    pub id: Uuid,
    pub source: Option<Uuid>,
    pub draft: RequestDraft,
    pub last_execution: Option<Uuid>,
    pub active_request_tab: usize,
    pub active_response_tab: usize,
    pub pretty_response: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionSnapshot {
    pub version: u32,
    pub tabs: Vec<TabSnapshot>,
    pub active_tab: usize,
    pub vertical_split: bool,
    pub sidebar_open: bool,
    #[serde(default)]
    pub navigation: String,
    #[serde(default)]
    pub selected_item: Option<Uuid>,
    #[serde(default)]
    pub selected_item_is_folder: bool,
    #[serde(default)]
    pub collapsed_folders: Vec<Uuid>,
    #[serde(default)]
    pub horizontal_sizes: Vec<f32>,
    #[serde(default)]
    pub vertical_sizes: Vec<f32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Folder {
    pub id: Uuid,
    pub parent: Option<Uuid>,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedRequest {
    pub id: Uuid,
    pub folder: Uuid,
    pub draft: RequestDraft,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Collections {
    pub version: u32,
    pub folders: Vec<Folder>,
    pub requests: Vec<SavedRequest>,
}

impl Default for Collections {
    fn default() -> Self {
        Self {
            version: 1,
            folders: vec![],
            requests: vec![],
        }
    }
}

impl Collections {
    pub fn add_folder(&mut self, name: String, parent: Option<Uuid>) -> Uuid {
        let id = Uuid::new_v4();
        self.folders.push(Folder { id, parent, name });
        id
    }

    pub fn request(&self, id: Uuid) -> Option<&SavedRequest> {
        self.requests.iter().find(|request| request.id == id)
    }

    pub fn descendants(&self, id: Uuid) -> Vec<Uuid> {
        let mut ids = vec![id];
        let mut index = 0;
        while index < ids.len() {
            let parent = ids[index];
            for folder in &self.folders {
                if folder.parent == Some(parent) && !ids.contains(&folder.id) {
                    ids.push(folder.id);
                }
            }
            index += 1;
        }
        ids
    }

    pub fn remove_folder(&mut self, id: Uuid) {
        let ids = self.descendants(id);
        self.folders.retain(|folder| !ids.contains(&folder.id));
        self.requests
            .retain(|request| !ids.contains(&request.folder));
    }

    pub fn validate(&self) -> StorageResult<()> {
        if self.version != 1 {
            return Err("Unsupported collection file version".into());
        }
        let mut ids = std::collections::HashSet::new();
        for folder in &self.folders {
            if folder.name.trim().is_empty() || !ids.insert(folder.id) {
                return Err("Collection folders must have names and unique IDs".into());
            }
            if let Some(parent) = folder.parent {
                if !self.folders.iter().any(|candidate| candidate.id == parent)
                    || self.descendants(folder.id).contains(&parent)
                {
                    return Err("Collection contains an invalid folder hierarchy".into());
                }
            }
        }
        for request in &self.requests {
            if !ids.insert(request.id)
                || !self
                    .folders
                    .iter()
                    .any(|folder| folder.id == request.folder)
            {
                return Err("Collection contains an invalid request reference".into());
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub theme: String,
    pub retention_days: Option<u32>,
    pub collection_directory: Option<PathBuf>,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            theme: "system".into(),
            retention_days: Some(30),
            collection_directory: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Outcome {
    Pending,
    Completed(HttpResponseData),
    Failed(HttpError),
    Interrupted,
}

impl Outcome {
    pub fn label(&self) -> String {
        match self {
            Self::Pending => "Sending".into(),
            Self::Completed(response) => response.status.to_string(),
            Self::Failed(HttpError::Cancelled) => "Cancelled".into(),
            Self::Failed(_) => "Failed".into(),
            Self::Interrupted => "Interrupted".into(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct HistorySummary {
    pub id: Uuid,
    pub timestamp: i64,
    pub method: String,
    pub url: String,
    pub status: String,
}

#[derive(Debug, Clone)]
pub struct HistoryEntry {
    pub request: HttpRequestSpec,
    pub outcome: Outcome,
}

#[derive(Clone)]
pub struct Store(Arc<StoreInner>);

struct StoreInner {
    directory: PathBuf,
    runtime: Handle,
    pool: SqlitePool,
}

pub struct StorageGlobal(pub Store);
impl Global for StorageGlobal {}

pub struct StorageFailureGlobal(pub String);
impl Global for StorageFailureGlobal {}

impl Store {
    pub fn open(directory: PathBuf, runtime: Handle) -> StorageResult<Self> {
        let mut builder = fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&directory)?;
        let options = SqliteConnectOptions::new()
            .filename(directory.join("workspace.sqlite3"))
            .create_if_missing(true)
            .journal_mode(sqlx::sqlite::SqliteJournalMode::Wal);
        let pool = runtime.block_on(
            SqlitePoolOptions::new()
                .max_connections(2)
                .connect_with(options),
        )?;
        let store = Self(Arc::new(StoreInner {
            directory,
            runtime,
            pool,
        }));
        store.0.runtime.block_on(async {
            let version: i64 = sqlx::query_scalar("PRAGMA user_version").fetch_one(&store.0.pool).await?;
            if version > 1 { return Err("Unsupported workspace database version".into()); }
            sqlx::query("CREATE TABLE IF NOT EXISTS session (id INTEGER PRIMARY KEY CHECK(id=1), snapshot BLOB NOT NULL)").execute(&store.0.pool).await?;
            sqlx::query("CREATE TABLE IF NOT EXISTS history (id TEXT PRIMARY KEY, timestamp INTEGER NOT NULL, method TEXT NOT NULL, url TEXT NOT NULL, status TEXT NOT NULL, request BLOB NOT NULL, outcome BLOB NOT NULL)").execute(&store.0.pool).await?;
            sqlx::query("CREATE INDEX IF NOT EXISTS history_timestamp ON history(timestamp DESC)").execute(&store.0.pool).await?;
            sqlx::query("PRAGMA user_version = 1").execute(&store.0.pool).await?;
            let interrupted = serde_json::to_vec(&Outcome::Interrupted)?;
            sqlx::query("UPDATE history SET status='Interrupted', outcome=? WHERE status='Sending'").bind(interrupted).execute(&store.0.pool).await?;
            Ok::<_, Box<dyn std::error::Error + Send + Sync>>(())
        })?;
        Ok(store)
    }

    pub fn directory(&self) -> &Path {
        &self.0.directory
    }

    pub fn preferences(&self) -> StorageResult<Preferences> {
        read_json(&self.directory().join("preferences.json"))
    }

    pub fn save_preferences(&self, preferences: &Preferences) -> StorageResult<()> {
        atomic_write(
            &self.directory().join("preferences.json"),
            &serde_json::to_vec_pretty(preferences)?,
        )
    }

    pub fn collection_path(&self, preferences: &Preferences) -> PathBuf {
        preferences
            .collection_directory
            .clone()
            .unwrap_or_else(|| self.directory().join("collections"))
            .join("collections.toml")
    }

    pub fn collections(&self, preferences: &Preferences) -> StorageResult<Collections> {
        let path = self.collection_path(preferences);
        let collections = match fs::read_to_string(path) {
            Ok(content) => toml::from_str::<Collections>(&content)?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Collections::default(),
            Err(error) => return Err(error.into()),
        };
        collections.validate()?;
        Ok(collections)
    }

    pub fn save_collections(
        &self,
        preferences: &Preferences,
        collections: &Collections,
    ) -> StorageResult<()> {
        collections.validate()?;
        atomic_write(
            &self.collection_path(preferences),
            toml::to_string_pretty(collections)?.as_bytes(),
        )
    }

    pub fn session(&self) -> StorageResult<Option<SessionSnapshot>> {
        let bytes: Option<Vec<u8>> = self.0.runtime.block_on(
            sqlx::query_scalar("SELECT snapshot FROM session WHERE id=1")
                .fetch_optional(&self.0.pool),
        )?;
        let snapshot: Option<SessionSnapshot> = bytes
            .map(|bytes| serde_json::from_slice(&bytes))
            .transpose()?;
        Ok(snapshot.filter(|snapshot| snapshot.version == 1))
    }

    pub fn save_session(&self, session: &SessionSnapshot) -> StorageResult<()> {
        let bytes = serde_json::to_vec(session)?;
        self.0.runtime.block_on(sqlx::query("INSERT INTO session(id, snapshot) VALUES(1, ?) ON CONFLICT(id) DO UPDATE SET snapshot=excluded.snapshot").bind(bytes).execute(&self.0.pool))?;
        Ok(())
    }

    pub fn begin_execution(&self, id: Uuid, spec: &HttpRequestSpec) -> StorageResult<()> {
        self.0.runtime.block_on(sqlx::query("INSERT INTO history(id, timestamp, method, url, status, request, outcome) VALUES(?, ?, ?, ?, 'Sending', ?, ?)")
            .bind(id.to_string()).bind(now()).bind(spec.method.as_str()).bind(&spec.url)
            .bind(serde_json::to_vec(spec)?).bind(serde_json::to_vec(&Outcome::Pending)?).execute(&self.0.pool))?;
        Ok(())
    }

    pub fn finish_execution(&self, id: Uuid, outcome: &Outcome) -> StorageResult<()> {
        self.0.runtime.block_on(
            sqlx::query("UPDATE history SET status=?, outcome=? WHERE id=? AND status='Sending'")
                .bind(outcome.label())
                .bind(serde_json::to_vec(outcome)?)
                .bind(id.to_string())
                .execute(&self.0.pool),
        )?;
        Ok(())
    }

    pub fn history(&self, search: &str, page: usize) -> StorageResult<Vec<HistorySummary>> {
        let offset = page
            .saturating_mul(HISTORY_PAGE_SIZE)
            .min(i64::MAX as usize) as i64;
        let rows = self.0.runtime.block_on(sqlx::query("SELECT id,timestamp,method,url,status FROM history WHERE instr(lower(method || ' ' || url || ' ' || status), lower(?)) > 0 ORDER BY timestamp DESC, rowid DESC LIMIT ? OFFSET ?").bind(search).bind((HISTORY_PAGE_SIZE + 1) as i64).bind(offset).fetch_all(&self.0.pool))?;
        rows.into_iter()
            .map(|row| {
                Ok(HistorySummary {
                    id: Uuid::parse_str(row.try_get::<&str, _>("id")?)?,
                    timestamp: row.try_get("timestamp")?,
                    method: row.try_get("method")?,
                    url: row.try_get("url")?,
                    status: row.try_get("status")?,
                })
            })
            .collect()
    }

    pub fn history_entry(&self, id: Uuid) -> StorageResult<Option<HistoryEntry>> {
        let row = self.0.runtime.block_on(
            sqlx::query("SELECT request,outcome FROM history WHERE id=?")
                .bind(id.to_string())
                .fetch_optional(&self.0.pool),
        )?;
        row.map(|row| {
            Ok(HistoryEntry {
                request: serde_json::from_slice(row.try_get("request")?)?,
                outcome: serde_json::from_slice(row.try_get("outcome")?)?,
            })
        })
        .transpose()
    }

    pub fn delete_history(&self, id: Uuid) -> StorageResult<()> {
        self.0.runtime.block_on(
            sqlx::query("DELETE FROM history WHERE id=?")
                .bind(id.to_string())
                .execute(&self.0.pool),
        )?;
        Ok(())
    }

    pub fn prune_history(&self, retention_days: Option<u32>) -> StorageResult<()> {
        if let Some(days) = retention_days {
            let threshold = now() - i64::from(days) * 86_400;
            self.0.runtime.block_on(
                sqlx::query("DELETE FROM history WHERE timestamp < ? AND status <> 'Sending'")
                    .bind(threshold)
                    .execute(&self.0.pool),
            )?;
        }
        Ok(())
    }
}

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

fn read_json<T: Default + DeserializeOwned>(path: &Path) -> StorageResult<T> {
    match fs::read(path) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(T::default()),
        Err(error) => Err(error.into()),
    }
}

pub fn atomic_write(path: &Path, bytes: &[u8]) -> StorageResult<()> {
    use std::io::Write;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let temporary = path.with_extension(format!("tmp-{}", Uuid::new_v4()));
    let result = (|| -> std::io::Result<()> {
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&temporary)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        // Keep the file closed before replacing it on Windows.
        drop(file);
        fs::rename(&temporary, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result.map_err(Into::into)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pulse_core::{HttpMethod, RawBodyKind, RequestBody, format::decode_response_body};

    #[test]
    fn collections_history_and_session_survive_reopening() {
        let directory = std::env::temp_dir().join(format!("pulse-storage-test-{}", Uuid::new_v4()));
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .unwrap();
        let store = Store::open(directory.clone(), runtime.handle().clone()).unwrap();
        let preferences = Preferences {
            theme: "midnight".into(),
            retention_days: None,
            collection_directory: None,
        };
        store.save_preferences(&preferences).unwrap();
        let mut collections = Collections::default();
        let collection = collections.add_folder("Test API".into(), None);
        let folder = collections.add_folder("Nested".into(), Some(collection));
        let mut spec = HttpRequestSpec::new("Create item");
        spec.url = "https://example.test/items?limit=10".into();
        spec.method = HttpMethod::Post;
        spec.params.push(KeyValueRow::new("limit", "10"));
        spec.headers.push(KeyValueRow {
            enabled: false,
            ..KeyValueRow::new("X-Test", "value")
        });
        spec.body = RequestBody::Raw {
            kind: RawBodyKind::Json,
            content: "{\"ok\":true}".into(),
        };
        let mut draft = RequestDraft::from_spec(spec.clone());
        draft
            .form_fields
            .push(KeyValueRow::new("retained", "inactive"));
        collections.requests.push(SavedRequest {
            id: spec.id,
            folder,
            draft: draft.clone(),
        });
        store.save_collections(&preferences, &collections).unwrap();
        let execution = Uuid::new_v4();
        store.begin_execution(execution, &spec).unwrap();
        let bytes = (0..=255).cycle().take(1024).collect::<Vec<u8>>();
        let response = HttpResponseData {
            status: 201,
            status_text: "Created".into(),
            version: "HTTP/1.1".into(),
            final_url: spec.url.clone(),
            headers: vec![("Content-Type".into(), "application/octet-stream".into())],
            raw_headers: vec![],
            body: decode_response_body(&bytes, Some("application/octet-stream")),
            size_bytes: bytes.len(),
            elapsed_ms: 25,
        };
        store
            .finish_execution(execution, &Outcome::Completed(response.clone()))
            .unwrap();
        let interrupted = Uuid::new_v4();
        store.begin_execution(interrupted, &spec).unwrap();
        let tab = TabSnapshot {
            id: Uuid::new_v4(),
            source: Some(spec.id),
            draft: draft.clone(),
            last_execution: Some(execution),
            active_request_tab: 2,
            active_response_tab: 1,
            pretty_response: false,
        };
        store
            .save_session(&SessionSnapshot {
                version: 1,
                tabs: vec![tab],
                active_tab: 0,
                vertical_split: true,
                sidebar_open: false,
                horizontal_sizes: vec![320., 640.],
                vertical_sizes: vec![300., 400.],
                navigation: "collections".into(),
                selected_item: Some(folder),
                selected_item_is_folder: true,
                collapsed_folders: vec![],
            })
            .unwrap();
        drop(store);
        let store = Store::open(directory.clone(), runtime.handle().clone()).unwrap();
        assert_eq!(store.preferences().unwrap().theme, "midnight");
        assert_eq!(
            store
                .collections(&preferences)
                .unwrap()
                .request(spec.id)
                .unwrap()
                .draft,
            draft
        );
        let history = store.history("example.test", 0).unwrap();
        assert_eq!(history.len(), 2);
        assert!(matches!(
            store.history_entry(interrupted).unwrap().unwrap().outcome,
            Outcome::Interrupted
        ));
        let item = store.history_entry(execution).unwrap().unwrap();
        assert_eq!(item.request, spec);
        assert!(matches!(item.outcome, Outcome::Completed(actual) if actual == response));
        let session = store.session().unwrap().unwrap();
        assert!(session.vertical_split && !session.sidebar_open);
        assert_eq!(session.tabs[0].draft, draft);
        assert_eq!(session.tabs[0].last_execution, Some(execution));
        assert_eq!(session.horizontal_sizes, vec![320., 640.]);
        store.delete_history(execution).unwrap();
        assert!(store.history_entry(execution).unwrap().is_none());
        store
            .0
            .runtime
            .block_on(
                sqlx::query("UPDATE history SET timestamp=? WHERE id=?")
                    .bind(now() - 3 * 86_400)
                    .bind(interrupted.to_string())
                    .execute(&store.0.pool),
            )
            .unwrap();
        store.prune_history(Some(1)).unwrap();
        assert!(store.history_entry(interrupted).unwrap().is_none());
        drop(store);
        drop(runtime);
        fs::remove_dir_all(directory).unwrap();
    }
}
