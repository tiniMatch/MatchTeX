use crate::collab::CollabHub;
use crate::compiler::CompileQueue;
use crate::config::AppConfig;
use crate::store::MetadataStore;
use std::sync::Arc;

#[derive(Clone)]
pub struct AppState {
    pub proofs: Arc<crate::snapshots::Proofs>,
    pub pairing: Arc<crate::agent::Pairing>,
    pub cfg: Arc<AppConfig>,
    pub store: MetadataStore,
    pub collab: Arc<CollabHub>,
    pub compiler: Arc<CompileQueue>,
}
