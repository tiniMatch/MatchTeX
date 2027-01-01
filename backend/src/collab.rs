use crate::config::AppConfig;
use crate::error::{AppError, AppResult};
use crate::fs_utils::{is_text_file, resolve_under_root, write_bytes_atomic};
use crate::store::MetadataStore;

// CodeMirror represents one line break as one position. Keep the original
// bytes on disk, in recovery records, and in Agent downloads.
fn disk_text(original: &str, old: &str, new: &str) -> String {
    if !original.contains("\r\n") {
        return new.into();
    }
    if !original
        .split_inclusive('\n')
        .any(|line| line.ends_with('\n') && !line.ends_with("\r\n"))
    {
        return new.replace('\n', "\r\n");
    }
    let lines: Vec<_> = original.split_inclusive('\n').collect();
    let mut out = String::new();
    for change in similar::TextDiff::configure()
        .timeout(std::time::Duration::from_millis(60))
        .diff_lines(old, new)
        .iter_all_changes()
    {
        match change.tag() {
            similar::ChangeTag::Equal => out.push_str(lines[change.old_index().unwrap()]),
            similar::ChangeTag::Insert => out.push_str(change.value()),
            similar::ChangeTag::Delete => {}
        }
    }
    out
}
use axum::extract::ws::{CloseFrame, Message, WebSocket};
use dashmap::DashMap;
use futures_util::{SinkExt, StreamExt};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use tokio::sync::{broadcast, mpsc, watch, Mutex, RwLock};
use uuid::Uuid;
use yrs::encoding::read::Read as YRead;
use yrs::encoding::write::Write as YWrite;
use yrs::updates::decoder::{Decode, DecoderV1};
#[cfg(test)]
use yrs::updates::encoder::Encode;
use yrs::updates::encoder::{Encoder, EncoderV1};
use yrs::{Doc, GetString, ReadTxn, Snapshot, StateVector, Text, Transact, Update};

// Standard y-websocket wire message types
const MSG_SYNC: u32 = 0;
const MSG_AWARENESS: u32 = 1;
const MSG_QUERY_AWARENESS: u32 = 3;
// Only guarded batches can mutate a room. A normal Yjs sync is read-only:
// a reconnect must never replay a stale deletion behind the editor's back.
const MSG_SAVE: u32 = 5;
const MSG_RETRY: u8 = 6;
const MSG_PROJECT: u8 = 7;
pub(crate) const DOCUMENT_HEADER: &[u8] = b"MatchTeX-Yjs\0v1\0";

fn pack_document(revision: Uuid, update: &[u8]) -> Vec<u8> {
    [DOCUMENT_HEADER, revision.as_bytes(), update].concat()
}

const SYNC_STEP1: u32 = 0;
const SYNC_STEP2: u32 = 1;
const SYNC_UPDATE: u32 = 2;

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct PeerPresence {
    pub conn_id: u64,
    pub user_id: u32,
    pub display_name: String,
    pub file_path: String,
}

#[derive(Clone)]
struct BroadcastPacket {
    sender_id: u64,
    payload: Vec<u8>,
}

struct CollabRoom {
    project_id: String,
    file_path: String,
    revision: Uuid,
    doc: RwLock<Doc>,
    session_id: Uuid,
    /// Once evicted (file overwritten/deleted/renamed/restored), old connections are closed and CANNOT write back!
    evicted: AtomicBool,
    shutdown_tx: watch::Sender<Option<Vec<u8>>>,
    tx: broadcast::Sender<BroadcastPacket>,
    awareness_by_conn: RwLock<HashMap<u64, Vec<u8>>>,
    peers: RwLock<HashMap<u64, PeerPresence>>,
}

pub struct CollabHub {
    cfg: Arc<AppConfig>,
    store: MetadataStore,
    /// key = "{project_id}::{file_path}"
    rooms: DashMap<String, Arc<CollabRoom>>,
    // Fixed stripes avoid leaking one lock per deleted project.
    project_gates: [Mutex<()>; 64],
    // Only an optimization for the preview badge. Commit/backup always verify actual bytes.
    source_hashes: DashMap<String, String>,
    next_conn_id: AtomicU64,
}

impl CollabHub {
    pub fn new(cfg: Arc<AppConfig>, store: MetadataStore) -> Arc<Self> {
        let hub = Arc::new(Self {
            cfg,
            store,
            rooms: DashMap::new(),
            source_hashes: DashMap::new(),
            project_gates: std::array::from_fn(|_| Mutex::new(())),
            next_conn_id: AtomicU64::new(1),
        });

        // Reclaim idle rooms. There are no deferred writes.
        let hub_bg = Arc::clone(&hub);
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(std::time::Duration::from_secs(3));
            loop {
                interval.tick().await;
                hub_bg.gc_rooms().await;
            }
        });

        hub
    }

    fn room_key(project_id: &str, file_path: &str) -> String {
        format!("{project_id}::{file_path}")
    }

    pub async fn lock_project(&self, project_id: &str) -> tokio::sync::MutexGuard<'_, ()> {
        let mut hash = DefaultHasher::new();
        project_id.hash(&mut hash);
        self.project_gates[hash.finish() as usize % self.project_gates.len()]
            .lock()
            .await
    }

    pub async fn lock_workspace_edit(&self, project_id: &str) -> tokio::sync::MutexGuard<'_, ()> {
        let guard = self.lock_project(project_id).await;
        self.source_hashes.remove(project_id);
        guard
    }

    // Cache for status polling. Agent reads, trial and apply recheck disk.
    pub fn remember_source_locked(&self, project_id: &str, hash: &str) {
        self.source_hashes.insert(project_id.into(), hash.into());
    }

    pub async fn source_hash_locked(&self, project_id: &str) -> AppResult<String> {
        if let Some(hash) = self.source_hashes.get(project_id) {
            return Ok(hash.clone());
        }
        self.hash_disk_locked(project_id).await
    }

    pub async fn refresh_source_hash_locked(&self, project_id: &str) -> AppResult<String> {
        self.hash_disk_locked(project_id).await
    }

    async fn hash_disk_locked(&self, project_id: &str) -> AppResult<String> {
        let root = self.cfg.workspaces_dir().join(project_id);
        let hash = tokio::task::spawn_blocking(move || crate::fs_utils::workspace_hash(&root))
            .await
            .map_err(anyhow::Error::from)??;
        self.remember_source_locked(project_id, &hash);
        Ok(hash)
    }

    pub async fn revision(&self, project_id: &str, file_path: &str) -> AppResult<Uuid> {
        let _guard = self.lock_project(project_id).await;
        Ok(self.get_or_load_room(project_id, file_path).await?.revision)
    }

    // Caller holds the project's gate across disk/DB lookup and publication.
    async fn get_or_load_room(
        &self,
        project_id: &str,
        file_path: &str,
    ) -> AppResult<Arc<CollabRoom>> {
        let ws_root = self.cfg.workspaces_dir().join(project_id);
        let (norm_path, disk_path) = resolve_under_root(&ws_root, file_path)?;
        if !disk_path.is_file() || !is_text_file(&norm_path) {
            return Err(AppError::NotFound("协作文件已移动或删除".into()));
        }
        let key = Self::room_key(project_id, &norm_path);
        if let Some(existing) = self.rooms.get(&key) {
            if !existing.evicted.load(Ordering::SeqCst) {
                return Ok(Arc::clone(&existing));
            }
        }

        let saved = self.store.load_yjs_state(project_id, &norm_path).await?;
        let (stored_revision, update) = match saved.as_deref() {
            Some(bytes) if bytes.starts_with(DOCUMENT_HEADER) => {
                let body = &bytes[DOCUMENT_HEADER.len()..];
                let id = body
                    .get(..16)
                    .and_then(|v| Uuid::from_slice(v).ok())
                    .ok_or_else(|| AppError::Internal("协作文档版本损坏".into()))?;
                (Some(id), Some(&body[16..]))
            }
            legacy => (None, legacy), // Existing installations store raw v1 updates.
        };
        let mut doc = Doc::new();
        let text = doc.get_or_insert_text("codemirror");
        if let Some(bytes) = update {
            let update = Update::decode_v1(bytes)
                .map_err(|_| AppError::Internal("协作记录无法读取".into()))?;
            doc.transact_mut()
                .apply_update(update)
                .map_err(|_| AppError::Internal("协作记录无法还原".into()))?;
        }
        // The .tex file is the commit point. After interruption between cache
        // persistence and the file swap, never resurrect the uncommitted cache.
        let content = std::fs::read_to_string(&disk_path)?;
        let cached = text.get_string(&doc.transact());
        let legacy = update.is_some() && stored_revision.is_none();
        if legacy && cached != content {
            // Pre-revision installations used the database as their authority.
            let backup = self
                .cfg
                .snapshots_dir()
                .join(project_id)
                .join(format!("migration-{}", Uuid::new_v4()))
                .join(&norm_path);
            write_bytes_atomic(&backup, content.as_bytes())?;
            write_bytes_atomic(&disk_path, cached.as_bytes())?;
            self.source_hashes.remove(project_id);
        }
        let content = if legacy { &cached } else { &content };
        let content = content.replace("\r\n", "\n");
        let same = update.is_some() && cached == content;
        if !same {
            doc = Doc::new();
            let text = doc.get_or_insert_text("codemirror");
            if !content.is_empty() {
                text.insert(&mut doc.transact_mut(), 0, &content);
            }
        }
        let revision = stored_revision
            .filter(|_| same)
            .unwrap_or_else(Uuid::new_v4);
        if stored_revision.is_none() || !same {
            // The first GET and concurrent joins must see one durable Yjs history,
            // including empty files and rooms reclaimed before anyone starts typing.
            let bytes = doc
                .transact()
                .encode_state_as_update_v1(&StateVector::default());
            self.store
                .save_yjs_state(project_id, &norm_path, &pack_document(revision, &bytes))
                .await?;
        }

        let (tx, _) = broadcast::channel(256);
        let (shutdown_tx, _) = watch::channel(None);
        let room = Arc::new(CollabRoom {
            project_id: project_id.to_string(),
            file_path: norm_path,
            revision,
            doc: RwLock::new(doc),
            session_id: Uuid::new_v4(),
            evicted: AtomicBool::new(false),
            shutdown_tx,
            tx,
            awareness_by_conn: RwLock::new(HashMap::new()),
            peers: RwLock::new(HashMap::new()),
        });

        let entry = self.rooms.entry(key).or_insert_with(|| Arc::clone(&room));
        Ok(Arc::clone(&entry))
    }

    // Caller holds the project gate. Validate on a private doc so malformed or
    // incomplete updates, failed writes and stale clients cannot leak to peers.
    async fn commit(&self, room: &CollabRoom, base: Snapshot, payload: &[u8]) -> AppResult<bool> {
        let (previous, old) = {
            let current = room.doc.read().await;
            let text = current.get_or_insert_text("codemirror");
            let tx = current.transact();
            if tx.snapshot() != base {
                return Ok(false);
            }
            (
                tx.encode_state_as_update_v1(&StateVector::default()),
                text.get_string(&tx),
            )
        };
        let next = Doc::new();
        let text = next.get_or_insert_text("codemirror");
        let (content, bytes) = {
            let invalid = |_| AppError::BadRequest("协作修改不完整".into());
            for data in [previous.as_slice(), payload] {
                let update = Update::decode_v1(data).map_err(invalid)?;
                next.transact_mut()
                    .apply_update(update)
                    .map_err(|_| AppError::BadRequest("协作修改无法应用".into()))?;
            }
            let tx = next.transact();
            if tx.store().pending_update().is_some() || tx.store().pending_ds().is_some() {
                return Err(AppError::Conflict("协作修改缺少前序版本".into()));
            }
            if tx.snapshot() == base {
                return Ok(true);
            }
            (
                text.get_string(&tx),
                tx.encode_state_as_update_v1(&StateVector::default()),
            )
        };
        let id = &room.project_id;
        let (_, file) = resolve_under_root(&self.cfg.workspaces_dir().join(id), &room.file_path)?;
        let original = std::fs::read_to_string(&file)?;
        if original != old && original.replace("\r\n", "\n") != old {
            self.invalidate_file(id, &room.file_path);
            return Err(AppError::Conflict("文件内容已更换".into()));
        }
        self.store
            .save_yjs_state(id, &room.file_path, &pack_document(room.revision, &bytes))
            .await?;
        if content != old {
            let content = disk_text(&original, &old, &content);
            write_bytes_atomic(&file, content.as_bytes())?;
            let dir = self.cfg.snapshots_dir().join(id).join("writing");
            if let Err(error) =
                crate::recovery::record(&dir, room.session_id, room.revision, &room.file_path, &original, &content)
            {
                self.source_hashes.remove(id);
                self.invalidate_file(id, &room.file_path);
                return Err(error);
            }
        }
        *room.doc.write().await = next;
        if content != old {
            if let Err(e) = self.store.touch_project(id, None).await {
                tracing::warn!(?e, "could not update project modification time");
            }
            self.notify(id, Some(&room.file_path), None);
        }
        Ok(true)
    }

    // No document content on this channel. Other chapters invalidate their index.
    pub fn notify(&self, id: &str, path: Option<&str>, moved: Option<&str>) {
        self.source_hashes.remove(id);
        let mut payload = vec![MSG_PROJECT];
        payload.extend(
            serde_json::json!({"path":path,"moved":moved})
                .to_string()
                .as_bytes(),
        );
        for entry in self.rooms.iter() {
            let room = entry.value();
            if room.project_id != id {
                continue;
            }
            if moved.is_some()
                && path.is_some_and(|p| {
                    room.file_path == p || room.file_path.starts_with(&format!("{p}/"))
                })
            {
                room.evicted.store(true, Ordering::SeqCst);
                room.shutdown_tx.send_replace(Some(payload.clone()));
            } else if Some(room.file_path.as_str()) != path {
                let _ = room.tx.send(BroadcastPacket {
                    sender_id: 0,
                    payload: payload.clone(),
                });
            }
        }
    }

    async fn gc_rooms(&self) {
        let entries: Vec<_> = self
            .rooms
            .iter()
            .map(|e| (e.key().clone(), e.value().clone()))
            .collect();
        for (key, room) in entries {
            let _guard = self.lock_project(&room.project_id).await;
            if room.peers.read().await.is_empty() {
                self.rooms.remove_if(&key, |_, current| {
                    Arc::ptr_eq(current, &room) && Arc::strong_count(current) == 2
                });
            }
        }
    }

    fn evict_room_arc(room: &CollabRoom) {
        if !room.evicted.swap(true, Ordering::SeqCst) {
            room.shutdown_tx.send_replace(None);
        }
    }

    /// Evict cached Yjs room and forcibly disconnect active sockets so stale edits can NEVER overwrite disk.
    pub fn invalidate_file(&self, project_id: &str, file_path: &str) {
        if let Some((_, room)) = self.rooms.remove(&Self::room_key(project_id, file_path)) {
            Self::evict_room_arc(&room);
        }
    }

    /// Evict a file OR all rooms nested inside a directory prefix (for folder delete/rename).
    pub fn invalidate_prefix(&self, project_id: &str, path_or_dir: &str) {
        let exact = Self::room_key(project_id, path_or_dir);
        let dir_pfx = format!("{project_id}::{}/", path_or_dir.trim_end_matches('/'));
        let keys: Vec<String> = self
            .rooms
            .iter()
            .filter(|e| e.key() == &exact || e.key().starts_with(&dir_pfx))
            .map(|e| e.key().clone())
            .collect();
        for k in keys {
            if let Some((_, room)) = self.rooms.remove(&k) {
                Self::evict_room_arc(&room);
            }
        }
    }

    /// Evict all active rooms for a project (used before snapshot restore or project delete).
    pub fn invalidate_project(&self, project_id: &str) {
        self.source_hashes.remove(project_id);
        let pfx = format!("{project_id}::");
        let keys: Vec<String> = self
            .rooms
            .iter()
            .filter(|e| e.key().starts_with(&pfx))
            .map(|e| e.key().clone())
            .collect();
        for k in keys {
            if let Some((_, room)) = self.rooms.remove(&k) {
                Self::evict_room_arc(&room);
            }
        }
    }

    /// Return current active online collaborators in a project.
    pub async fn active_peers(&self, project_id: &str) -> Vec<PeerPresence> {
        let pfx = format!("{project_id}::");
        let rooms: Vec<Arc<CollabRoom>> = self
            .rooms
            .iter()
            .filter(|e| e.key().starts_with(&pfx))
            .map(|e| Arc::clone(e.value()))
            .collect();
        let mut out = Vec::new();
        for r in rooms {
            let peers = r.peers.read().await;
            out.extend(peers.values().cloned());
        }
        out
    }

    /// Handle an incoming `y-websocket` connection for `(project_id, file_path)`.
    pub async fn handle_socket(
        self: Arc<Self>,
        mut socket: WebSocket,
        project_id: String,
        file_path: String,
        revision: Option<String>,
        user_id: u32,
        display_name: String,
        can_edit: bool,
        #[cfg(feature = "server")] headers: axum::http::HeaderMap,
    ) {
        let initial = self.lock_project(&project_id).await;
        #[cfg(feature = "server")]
        let mut permissions = self.store.sessions.changed.subscribe();
        #[cfg(feature = "server")]
        let valid = || async {
            let role = self.store.get_member_role(&project_id, user_id).await.ok().flatten();
            role.is_some_and(|r| r.can_edit() == can_edit)
                && self.store.sessions.user(&self.cfg, &headers).is_some_and(|u| u.id == user_id)
        };
        #[cfg(feature = "server")]
        if !valid().await { return; }
        let room = match self.get_or_load_room(&project_id, &file_path).await {
            Ok(room)
                if revision.as_deref().and_then(|r| Uuid::parse_str(r).ok())
                    == Some(room.revision) =>
            {
                room
            }
            result => {
                let (code, reason) = match result {
                    Ok(_) => (4409, "file revision changed"),
                    Err(AppError::NotFound(_)) => (4404, "file no longer exists"),
                    Err(e) => {
                        tracing::warn!(error = ?e, "Failed to open collab room");
                        (1011, "could not open file")
                    }
                };
                drop(initial);
                let _ = socket
                    .send(Message::Close(Some(CloseFrame {
                        code,
                        reason: reason.into(),
                    })))
                    .await;
                return;
            }
        };

        let conn_id = self.next_conn_id.fetch_add(1, Ordering::Relaxed);
        room.peers.write().await.insert(
            conn_id,
            PeerPresence {
                conn_id,
                user_id,
                display_name,
                file_path: room.file_path.clone(),
            },
        );

        let (mut ws_sink, mut ws_stream) = socket.split();
        let (out_tx, mut out_rx) = mpsc::channel::<Vec<u8>>(256);
        let mut bcast_rx = room.tx.subscribe();
        let mut shutdown_rx = room.shutdown_tx.subscribe();
        let mut shutdown_rx_read = room.shutdown_tx.subscribe();
        drop(initial);

        // Start writer task FIRST before enqueuing initial frames so channel can never deadlock!
        let write_task = tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = shutdown_rx.changed() => {
                        let last=shutdown_rx.borrow().clone();
                        if let Some(frame)=last {let _=ws_sink.send(Message::Binary(frame)).await;}
                        let _ = ws_sink.send(Message::Close(None)).await;
                        break;
                    }
                    Some(msg) = out_rx.recv() => {
                        if ws_sink.send(Message::Binary(msg)).await.is_err() {
                            break;
                        }
                    }
                    res = bcast_rx.recv() => {
                        match res {
                            Ok(pkt) => {
                                if pkt.sender_id != conn_id {
                                    if ws_sink.send(Message::Binary(pkt.payload)).await.is_err() {
                                        break;
                                    }
                                }
                            }
                            Err(broadcast::error::RecvError::Lagged(_)) => {
                                // Force clean reconnect & full state-vector resync for lagged slow peer
                                let _ = ws_sink.send(Message::Close(None)).await;
                                break;
                            }
                            Err(broadcast::error::RecvError::Closed) => break,
                        }
                    }
                    else => break,
                }
            }
        });

        let awareness: Vec<_> = room
            .awareness_by_conn
            .read()
            .await
            .values()
            .cloned()
            .collect();
        for payload in awareness {
            let _ = out_tx.send(encode_awareness_message(&payload)).await;
        }

        // Membership changes and logout must also reach an idle reader.
        #[cfg(feature = "server")]
        let revoked = async {
            loop {
                tokio::select! {
                    _ = permissions.changed() => (),
                    _ = tokio::time::sleep(std::time::Duration::from_secs(10)) => (),
                }
                if !valid().await { break; }
            }
        };
        #[cfg(not(feature = "server"))]
        let revoked = std::future::pending::<()>();
        tokio::pin!(revoked);
        loop {
            tokio::select! {
                biased;
                _ = &mut revoked => break,
                _ = shutdown_rx_read.changed() => break,
                next_frame = ws_stream.next() => {
                    match next_frame {
                        Some(Ok(Message::Binary(data))) => {
                            let _guard = self.lock_project(&project_id).await;
                            #[cfg(feature = "server")]
                            if !valid().await { break; }
                            if room.evicted.load(Ordering::SeqCst) {
                                break;
                            }
                            if let Err(e) =
                                self.process_frame(&room, conn_id, can_edit, &data, &out_tx).await
                            {
                                tracing::debug!(error = ?e, "Closing unsynchronized collaboration socket");
                                break;
                            }
                        }
                        Some(Ok(Message::Close(_))) | None => break,
                        _ => {}
                    }
                }
            }
        }

        if room.evicted.load(Ordering::SeqCst) {
            let _ = tokio::time::timeout(std::time::Duration::from_secs(2), write_task).await;
        } else {
            write_task.abort();
        }
        room.peers.write().await.remove(&conn_id);
        room.awareness_by_conn.write().await.remove(&conn_id);
    }

    async fn process_frame(
        &self,
        room: &CollabRoom,
        conn_id: u64,
        can_edit: bool,
        data: &[u8],
        out_tx: &mpsc::Sender<Vec<u8>>,
    ) -> Result<(), String> {
        let mut decoder = DecoderV1::from(data);
        let msg_type: u32 = decoder.read_var().map_err(|e| e.to_string())?;
        let send = |frame| out_tx.try_send(frame).map_err(|e| e.to_string());
        match msg_type {
            MSG_SYNC => {
                let kind: u32 = decoder.read_var().map_err(|e| e.to_string())?;
                if kind != SYNC_STEP1 {
                    return Err("unguarded collaboration write".into());
                }
                let payload = decoder.read_buf().map_err(|e| e.to_string())?;
                let sv = StateVector::decode_v1(payload).map_err(|e| e.to_string())?;
                let doc = room.doc.read().await;
                let delta = doc.transact().encode_state_as_update_v1(&sv);
                send(encode_sync_message(SYNC_STEP2, &delta))?;
            }
            MSG_SAVE if can_edit => {
                let base = Snapshot::decode_v1(decoder.read_buf().map_err(|e| e.to_string())?)
                    .map_err(|e| e.to_string())?;
                let payload = decoder.read_buf().map_err(|e| e.to_string())?;
                if self
                    .commit(room, base.clone(), payload)
                    .await
                    .map_err(|e| e.to_string())?
                {
                    send(vec![MSG_SAVE as u8])?;
                    let _ = room.tx.send(BroadcastPacket {
                        sender_id: conn_id,
                        payload: encode_sync_message(SYNC_UPDATE, payload),
                    });
                } else {
                    let doc = room.doc.read().await;
                    let delta = doc.transact().encode_state_as_update_v1(&base.state_map);
                    send(encode_sync_message(SYNC_STEP2, &delta))?;
                    send(vec![MSG_RETRY])?;
                }
            }
            MSG_AWARENESS => {
                let payload = decoder.read_buf().map_err(|e| e.to_string())?;
                room.awareness_by_conn
                    .write()
                    .await
                    .insert(conn_id, payload.to_vec());
                let _ = room.tx.send(BroadcastPacket {
                    sender_id: conn_id,
                    payload: encode_awareness_message(payload),
                });
            }
            MSG_QUERY_AWARENESS => {
                let aw = room.awareness_by_conn.read().await;
                for payload in aw.values() {
                    out_tx
                        .try_send(encode_awareness_message(payload))
                        .map_err(|e| e.to_string())?;
                }
            }
            _ => {}
        }

        Ok(())
    }
}

pub fn encode_sync_message(sync_type: u32, payload: &[u8]) -> Vec<u8> {
    let mut enc = EncoderV1::new();
    enc.write_var(MSG_SYNC);
    enc.write_var(sync_type);
    enc.write_buf(payload);
    enc.to_vec()
}

pub fn encode_awareness_message(payload: &[u8]) -> Vec<u8> {
    let mut enc = EncoderV1::new();
    enc.write_var(MSG_AWARENESS);
    enc.write_buf(payload);
    enc.to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn fixture() -> (Arc<CollabHub>, std::path::PathBuf) {
        let mut cfg: AppConfig =
            toml::from_str(include_str!("../config/config.example.toml")).unwrap();
        let dir = std::env::temp_dir().join(format!("matchtex-collab-test-{}", Uuid::new_v4()));
        cfg.server.data_dir = dir.to_string_lossy().into_owned();
        let workspace = cfg.workspaces_dir().join("p");
        std::fs::create_dir_all(&workspace).unwrap();
        std::fs::write(workspace.join("a.tex"), "BASE").unwrap();
        let store = MetadataStore::connect(&cfg).await.unwrap();
        (CollabHub::new(Arc::new(cfg), store), dir)
    }

    #[tokio::test]
    async fn agent_read_refreshes_status_after_an_attachment_changes_on_disk() {
        let (hub, dir) = fixture().await;
        let _guard = hub.lock_project("p").await;
        let doc = hub.cfg.workspaces_dir().join("p/template.docx");
        std::fs::write(&doc, b"original").unwrap();
        let before = hub.source_hash_locked("p").await.unwrap();
        std::fs::write(doc, b"modified").unwrap();
        let now = hub.refresh_source_hash_locked("p").await.unwrap();
        assert_ne!(before, now);
        assert_eq!(hub.source_hash_locked("p").await.unwrap(), now);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn editor_offsets_do_not_change_untouched_line_endings() {
        assert_eq!(
            disk_text("甲\r\n80\r\n", "甲\n80\n", "甲\n78\n新\n"),
            "甲\r\n78\r\n新\r\n"
        );
        assert_eq!(
            disk_text("甲\r\n80\n乙\r\n", "甲\n80\n乙\n", "甲\n79\n乙\n"),
            "甲\r\n79\n乙\r\n"
        );
    }

    #[tokio::test]
    async fn concurrent_first_open_reuses_persisted_revision_and_seed() {
        let (hub, dir) = fixture().await;
        let (a, b) = tokio::join!(hub.revision("p", "a.tex"), hub.revision("p", "a.tex"));
        let rev = a.unwrap();
        assert_eq!(rev, b.unwrap());
        let saved = hub
            .store
            .load_yjs_state("p", "a.tex")
            .await
            .unwrap()
            .unwrap();
        let hub2 = CollabHub::new(hub.cfg.clone(), hub.store.clone());
        assert_eq!(rev, hub2.revision("p", "a.tex").await.unwrap());
        assert_eq!(
            saved,
            hub2.store
                .load_yjs_state("p", "a.tex")
                .await
                .unwrap()
                .unwrap()
        );

        {
            let _guard = hub.lock_project("p").await;
            hub.invalidate_file("p", "a.tex");
            hub.store.delete_yjs_state("p", "a.tex").await.unwrap();
            std::fs::write(hub.cfg.workspaces_dir().join("p/a.tex"), "replacement").unwrap();
        }
        assert_ne!(rev, hub.revision("p", "a.tex").await.unwrap());
        assert!(matches!(
            hub.revision("p", "gone/a.tex").await,
            Err(AppError::NotFound(_))
        ));
        assert!(!hub.cfg.workspaces_dir().join("p/gone").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn guarded_batches_reject_a_stale_base_even_for_deletions() {
        let (hub, dir) = fixture().await;
        let room = hub.get_or_load_room("p", "a.tex").await.unwrap();
        let doc = Doc::new();
        let text = doc.get_or_insert_text("codemirror");
        let initial = room
            .doc
            .read()
            .await
            .transact()
            .encode_state_as_update_v1(&StateVector::default());
        doc.transact_mut()
            .apply_update(Update::decode_v1(&initial).unwrap())
            .unwrap();
        let base = doc.transact().snapshot();
        text.remove_range(&mut doc.transact_mut(), 1, 2);
        let patch = doc.transact().encode_state_as_update_v1(&base.state_map);
        assert!(hub.commit(&room, base.clone(), &patch).await.unwrap());
        assert!(!hub.commit(&room, base, &patch).await.unwrap());
        assert_eq!(
            std::fs::read_to_string(hub.cfg.workspaces_dir().join("p/a.tex")).unwrap(),
            "BE"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn legacy_yjs_state_keeps_history_when_revision_is_assigned() {
        let (hub, dir) = fixture().await;
        let old = Doc::new();
        old.get_or_insert_text("codemirror")
            .insert(&mut old.transact_mut(), 0, "legacy");
        let state = old
            .transact()
            .encode_state_as_update_v1(&StateVector::default());
        hub.store
            .save_yjs_state("p", "a.tex", &state)
            .await
            .unwrap();
        let _guard = hub.lock_project("p").await;
        let room = hub.get_or_load_room("p", "a.tex").await.unwrap();
        let doc = room.doc.read().await;
        assert_eq!(doc.transact().state_vector(), old.transact().state_vector());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn test_yjs_wire_sync_roundtrip() {
        let doc_a = Doc::new();
        {
            let txt = doc_a.get_or_insert_text("codemirror");
            let mut txn = doc_a.transact_mut();
            txt.insert(&mut txn, 0, "\\section{校园步行时间研究}");
        }

        let doc_b = Doc::new();
        let sv_b = doc_b.transact().state_vector().encode_v1();
        let diff_from_a = doc_a
            .transact()
            .encode_state_as_update_v1(&StateVector::decode_v1(&sv_b).unwrap());
        let wire = encode_sync_message(SYNC_STEP2, &diff_from_a);

        let mut dec = DecoderV1::from(wire.as_slice());
        assert_eq!(dec.read_var::<u32>().unwrap(), MSG_SYNC);
        assert_eq!(dec.read_var::<u32>().unwrap(), SYNC_STEP2);
        let buf = dec.read_buf().unwrap();
        let upd = Update::decode_v1(buf).unwrap();
        {
            let mut txn = doc_b.transact_mut();
            txn.apply_update(upd).unwrap();
        }

        let txt_b = doc_b.get_or_insert_text("codemirror");
        assert_eq!(
            txt_b.get_string(&doc_b.transact()),
            "\\section{校园步行时间研究}"
        );
    }

    #[tokio::test]
    async fn missing_predecessor_never_reaches_the_file_or_ack() {
        let (hub, dir) = fixture().await;
        let room = hub.get_or_load_room("p", "a.tex").await.unwrap();
        let client = Doc::new();
        let text = client.get_or_insert_text("codemirror");
        text.insert(&mut client.transact_mut(), 0, "a");
        let sv = client.transact().state_vector();
        text.insert(&mut client.transact_mut(), 1, "b");
        let incomplete = client.transact().encode_state_as_update_v1(&sv);
        let base = room.doc.read().await.transact().snapshot();
        let mut enc = EncoderV1::new();
        enc.write_var(MSG_SAVE);
        enc.write_buf(base.encode_v1());
        enc.write_buf(incomplete);
        let (tx, mut rx) = mpsc::channel(4);
        assert!(hub
            .process_frame(&room, 1, true, &enc.to_vec(), &tx)
            .await
            .is_err());
        assert!(rx.try_recv().is_err());
        assert_eq!(room.doc.read().await.transact().snapshot(), base);
        assert_eq!(
            std::fs::read_to_string(hub.cfg.workspaces_dir().join("p/a.tex")).unwrap(),
            "BASE"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }
}
