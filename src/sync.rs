use ahash::AHashMap;
use serde::{Deserialize, Serialize};

/// Latest reading position for a book on a device.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReadingPosition {
    pub book_id: String,
    pub spine_index: usize,
    pub char_offset: usize,
    pub cfi: String,
    pub progression: f64,
    pub updated_at_ms: u64,
    pub device_id: String,
}

/// Synced highlight, bookmark, or note with tombstone support (`deleted: true`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncedAnnotation {
    pub id: String,
    pub book_id: String,
    pub cfi: String,
    pub quote: String,
    pub note: Option<String>,
    pub color: Option<String>,
    pub deleted: bool,
    pub updated_at_ms: u64,
    pub device_id: String,
}

/// Immutable reading telemetry session record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadingSession {
    pub session_id: String,
    pub book_id: String,
    pub started_at_ms: u64,
    pub duration_secs: u64,
    pub pages_read: u32,
    pub device_id: String,
}

/// KOReader Progress Sync API payload adapter.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KoreaderProgress {
    pub document: String,
    pub progress: String,
    pub percentage: f64,
    pub device: String,
    pub timestamp: u64,
}

impl KoreaderProgress {
    /// Convert a [`ReadingPosition`] into a KOReader-compatible sync payload.
    pub fn from_position(pos: &ReadingPosition, device_name: impl Into<String>) -> Self {
        Self {
            document: pos.book_id.clone(),
            progress: pos.cfi.clone(),
            percentage: pos.progression.clamp(0.0, 1.0),
            device: device_name.into(),
            timestamp: pos.updated_at_ms / 1000,
        }
    }
}

impl ReadingPosition {
    /// Convert a [`KoreaderProgress`] payload into a [`ReadingPosition`].
    pub fn from_koreader(kr: &KoreaderProgress) -> Self {
        let spine_index = crate::cfi::Cfi::parse(&kr.progress)
            .map(|c| c.spine_index())
            .unwrap_or(0);
        Self {
            book_id: kr.document.clone(),
            spine_index,
            char_offset: 0,
            cfi: kr.progress.clone(),
            progression: kr.percentage.clamp(0.0, 1.0),
            updated_at_ms: kr.timestamp.saturating_mul(1000),
            device_id: kr.device.clone(),
        }
    }
}

/// Conflict-free (LWW CRDT) cross-device sync state for reading positions, annotations, and sessions.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SyncState {
    pub positions: AHashMap<String, ReadingPosition>,
    pub annotations: AHashMap<String, SyncedAnnotation>,
    pub sessions: AHashMap<String, ReadingSession>,
}

impl SyncState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Record or update the reading position for a book using Last-Write-Wins `(updated_at_ms, device_id)`.
    pub fn set_position(&mut self, pos: ReadingPosition) {
        let replace = self.positions.get(&pos.book_id).is_none_or(|cur| {
            lww_wins(
                pos.updated_at_ms,
                &pos.device_id,
                cur.updated_at_ms,
                &cur.device_id,
            )
        });
        if replace {
            self.positions.insert(pos.book_id.clone(), pos);
        }
    }

    /// Insert or update a highlight/bookmark/note using Last-Write-Wins `(updated_at_ms, device_id)`.
    pub fn upsert_annotation(&mut self, ann: SyncedAnnotation) {
        let replace = self.annotations.get(&ann.id).is_none_or(|cur| {
            lww_wins(
                ann.updated_at_ms,
                &ann.device_id,
                cur.updated_at_ms,
                &cur.device_id,
            )
        });
        if replace {
            self.annotations.insert(ann.id.clone(), ann);
        }
    }

    /// Mark an annotation as deleted (tombstone) at `updated_at_ms`.
    pub fn delete_annotation(
        &mut self,
        id: &str,
        book_id: &str,
        updated_at_ms: u64,
        device_id: &str,
    ) {
        let existing = self.annotations.get(id).cloned();
        let tomb = match existing {
            Some(mut a) => {
                a.deleted = true;
                a.updated_at_ms = updated_at_ms;
                a.device_id = device_id.to_string();
                a
            }
            None => SyncedAnnotation {
                id: id.to_string(),
                book_id: book_id.to_string(),
                cfi: String::new(),
                quote: String::new(),
                note: None,
                color: None,
                deleted: true,
                updated_at_ms,
                device_id: device_id.to_string(),
            },
        };
        self.upsert_annotation(tomb);
    }

    /// Record a reading session (deduplicated by `session_id`).
    pub fn record_session(&mut self, session: ReadingSession) {
        self.sessions
            .entry(session.session_id.clone())
            .or_insert(session);
    }

    /// Commutative, associative, idempotent CRDT merge from `remote` into `self`.
    pub fn merge(&mut self, remote: &SyncState) {
        for pos in remote.positions.values() {
            self.set_position(pos.clone());
        }
        for ann in remote.annotations.values() {
            self.upsert_annotation(ann.clone());
        }
        for sess in remote.sessions.values() {
            self.record_session(sess.clone());
        }
    }

    /// Return non-deleted annotations for `book_id`.
    pub fn active_annotations(&self, book_id: &str) -> Vec<&SyncedAnnotation> {
        let mut out: Vec<&SyncedAnnotation> = self
            .annotations
            .values()
            .filter(|a| a.book_id == book_id && !a.deleted)
            .collect();
        out.sort_by(|a, b| {
            a.updated_at_ms
                .cmp(&b.updated_at_ms)
                .then_with(|| a.id.cmp(&b.id))
        });
        out
    }

    /// Extract a minimal delta containing only items updated at or after `since_ms`.
    pub fn delta_since(&self, since_ms: u64) -> SyncState {
        SyncState {
            positions: self
                .positions
                .iter()
                .filter(|(_, p)| p.updated_at_ms >= since_ms)
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
            annotations: self
                .annotations
                .iter()
                .filter(|(_, a)| a.updated_at_ms >= since_ms)
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
            sessions: self
                .sessions
                .iter()
                .filter(|(_, s)| s.started_at_ms >= since_ms)
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
        }
    }

    /// Total reading duration across recorded sessions for `book_id` (or all books if `None`).
    pub fn total_reading_secs(&self, book_id: Option<&str>) -> u64 {
        self.sessions
            .values()
            .filter(|s| book_id.is_none_or(|id| s.book_id == id))
            .map(|s| s.duration_secs)
            .sum()
    }
}

fn lww_wins(new_ts: u64, new_dev: &str, cur_ts: u64, cur_dev: &str) -> bool {
    (new_ts, new_dev) > (cur_ts, cur_dev)
}
