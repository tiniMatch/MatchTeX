use crate::config::AppConfig;
use crate::error::{AppError, AppResult};
use crate::fs_utils::write_bytes_atomic;
use crate::models::{
    AuthUser, CompileJob, EditorPrefs, MemberRole, Project, ProjectMember, Snapshot, UserProfile,
};
use chrono::{NaiveDateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::RwLock;

#[derive(Clone)]
pub struct MetadataStore {
    path: PathBuf,
    state: Arc<RwLock<LocalState>>,
    #[cfg(feature = "server")]
    pub sessions: Arc<crate::server::Sessions>,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct LocalState {
    #[serde(default)]
    connections: Vec<AgentConnection>,
    pub users: HashMap<u32, UserProfile>,
    pub projects: HashMap<String, Project>,
    pub members: Vec<ProjectMember>,
    pub yjs_docs: HashMap<String, Vec<u8>>, // key = "{project_id}::{file_path}"
    pub snapshots: Vec<Snapshot>,
    pub compile_jobs: Vec<CompileJob>,
}

// Only the store ever serializes these rows. Browser responses use a public projection.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentConnection {
    pub id: String,
    pub user_id: u32,
    pub name: String,
    pub project_id: Option<String>,
    pub token_hash: String,
    #[cfg(feature = "server")]
    #[serde(default)]
    pub account_version: Option<String>,
    pub created_at: NaiveDateTime,
    pub expires_at: NaiveDateTime,
}

impl MetadataStore {
    pub async fn connect(cfg: &AppConfig) -> anyhow::Result<Self> {
        let path = cfg.data_path().join("metadata.json");
        let state = match std::fs::read(&path) {
            Ok(raw) => serde_json::from_slice(&raw).map_err(|err| {
                anyhow::anyhow!(
                    "无法读取 {}，已停止启动以保护本地项目: {err}",
                    path.display()
                )
            })?,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => LocalState::default(),
            Err(err) => return Err(err.into()),
        };
        Ok(Self {
            path,
            state: Arc::new(RwLock::new(state)),
            #[cfg(feature = "server")]
            sessions: Default::default(),
        })
    }

    async fn flush_local(&self) -> AppResult<()> {
        let guard = self.state.read().await;
        let bytes = serde_json::to_vec(&*guard)
            .map_err(|e| AppError::Internal(format!("序列化本地元数据失败: {e}")))?;
        write_bytes_atomic(&self.path, &bytes)?;
        Ok(())
    }

    pub async fn upsert_user_profile(&self, user: &AuthUser) -> AppResult<()> {
        let now = Utc::now();
        {
            let mut st = self.state.write().await;
            st.users
                .entry(user.id)
                .and_modify(|p| {
                    p.email = user.email.clone();
                    p.display_name = user.display_name.clone();
                    p.last_seen_at = now;
                })
                .or_insert_with(|| UserProfile {
                    user_id: user.id,
                    email: user.email.clone(),
                    display_name: user.display_name.clone(),
                    theme_pref: "auto".into(),
                    editor_prefs: EditorPrefs::default(),
                    last_seen_at: now,
                });
        }
        self.flush_local().await?;
        Ok(())
    }

    pub async fn get_user_profile(&self, user_id: u32) -> AppResult<Option<UserProfile>> {
        let st = self.state.read().await;
        Ok(st.users.get(&user_id).cloned())
    }

    pub async fn update_user_prefs(
        &self,
        user_id: u32,
        theme_pref: Option<String>,
        editor_prefs: Option<EditorPrefs>,
    ) -> AppResult<()> {
        {
            let mut st = self.state.write().await;
            if let Some(p) = st.users.get_mut(&user_id) {
                if let Some(theme) = theme_pref {
                    p.theme_pref = theme;
                }
                if let Some(prefs) = editor_prefs {
                    p.editor_prefs = prefs;
                }
            }
        }
        self.flush_local().await?;
        Ok(())
    }

    pub async fn create_project(&self, project: &Project, owner: &AuthUser) -> AppResult<()> {
        {
            let mut st = self.state.write().await;
            st.projects.insert(project.id.clone(), project.clone());
            st.members.push(ProjectMember {
                project_id: project.id.clone(),
                user_id: owner.id,
                display_name: owner.display_name.clone(),
                email: owner.email.clone(),
                role: MemberRole::Owner,
                joined_at: project.created_at,
            });
        }
        self.flush_local().await?;
        Ok(())
    }

    pub async fn list_projects_for_user(&self, user_id: u32) -> AppResult<Vec<Project>> {
        let st = self.state.read().await;
        let mut list: Vec<Project> = st
            .members
            .iter()
            .filter(|m| m.user_id == user_id)
            .filter_map(|m| {
                let mut p = st.projects.get(&m.project_id)?.clone();
                p.role = Some(m.role);
                p.member_count = st.members.iter().filter(|x| x.project_id == p.id).count() as i64;
                Some(p)
            })
            .collect();
        list.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        Ok(list)
    }

    pub async fn get_project(&self, project_id: &str) -> AppResult<Option<Project>> {
        let st = self.state.read().await;
        Ok(st.projects.get(project_id).cloned().map(|mut p| {
            p.member_count = st.members.iter().filter(|x| x.project_id == p.id).count() as i64;
            p
        }))
    }

    pub async fn update_project(
        &self,
        project_id: &str,
        title: Option<String>,
        description: Option<String>,
        compiler: Option<String>,
        main_file: Option<String>,
        is_archived: Option<bool>,
    ) -> AppResult<()> {
        let now = Utc::now();
        {
            let mut st = self.state.write().await;
            let p = st
                .projects
                .get_mut(project_id)
                .ok_or_else(|| AppError::NotFound("项目不存在".into()))?;
            if let Some(v) = title {
                p.title = v;
            }
            if let Some(v) = description {
                p.description = v;
            }
            if let Some(v) = compiler {
                p.compiler = v;
            }
            if let Some(v) = main_file {
                p.main_file = v;
            }
            if let Some(v) = is_archived {
                p.is_archived = v;
            }
            p.updated_at = now;
        }
        self.flush_local().await?;
        Ok(())
    }

    pub async fn touch_project(
        &self,
        project_id: &str,
        storage_bytes: Option<i64>,
    ) -> AppResult<()> {
        let now = Utc::now();
        {
            let mut st = self.state.write().await;
            if let Some(p) = st.projects.get_mut(project_id) {
                if let Some(bytes) = storage_bytes {
                    p.storage_bytes = bytes;
                }
                p.updated_at = now;
            }
        }
        self.flush_local().await?;
        Ok(())
    }

    pub async fn delete_project(&self, project_id: &str) -> AppResult<()> {
        {
            let mut st = self.state.write().await;
            st.projects.remove(project_id);
            st.members.retain(|m| m.project_id != project_id);
            let pfx = format!("{project_id}::");
            st.yjs_docs.retain(|k, _| !k.starts_with(&pfx));
            st.snapshots.retain(|s| s.project_id != project_id);
            st.compile_jobs.retain(|j| j.project_id != project_id);
            st.connections
                .retain(|t| t.project_id.as_deref() != Some(project_id));
        }
        self.flush_local().await?;
        Ok(())
    }

    pub async fn get_member_role(
        &self,
        project_id: &str,
        user_id: u32,
    ) -> AppResult<Option<MemberRole>> {
        let st = self.state.read().await;
        Ok(st
            .members
            .iter()
            .find(|m| m.project_id == project_id && m.user_id == user_id)
            .map(|m| m.role))
    }

    #[cfg(feature = "server")]
    pub async fn account_user(&self, name: &str) -> AppResult<AuthUser> {
        let mut st = self.state.write().await;
        let email = format!("{name}@selfhost.invalid");
        let id = st.users.values().find(|p| p.email == email).map(|p| p.user_id);
        let user = AuthUser {
            id: id.unwrap_or_else(|| st.users.keys().copied().max().unwrap_or(0) + 1),
            email, display_name: name.to_owned(), is_admin: false,
            via_agent: false, token_project_scope: None,
        };
        if id.is_none() {
            st.users.insert(user.id, UserProfile {
                user_id: user.id, email: user.email.clone(), display_name: name.into(),
                theme_pref: "auto".into(), editor_prefs: EditorPrefs::default(), last_seen_at: Utc::now(),
            });
            drop(st);
            self.flush_local().await?;
        }
        Ok(user)
    }

    #[cfg(feature = "server")]
    pub async fn members(&self, project: &str) -> Vec<ProjectMember> {
        self.state.read().await.members.iter()
            .filter(|m| m.project_id == project).cloned().collect()
    }

    #[cfg(any(test, feature = "server"))]
    pub async fn upsert_member(
        &self,
        project_id: &str,
        user: &AuthUser,
        role: MemberRole,
    ) -> AppResult<()> {
        if let Some(existing) = self.get_member_role(project_id, user.id).await? {
            if existing == MemberRole::Owner && role != MemberRole::Owner {
                return Err(AppError::BadRequest(
                    "不能修改项目创建者的所有者身份".into(),
                ));
            }
        }
        let now = Utc::now();
        {
            let mut st = self.state.write().await;
            if let Some(m) = st
                .members
                .iter_mut()
                .find(|m| m.project_id == project_id && m.user_id == user.id)
            {
                if m.role != MemberRole::Owner {
                    m.role = role;
                }
            } else {
                st.members.push(ProjectMember {
                    project_id: project_id.to_string(),
                    user_id: user.id,
                    display_name: user.display_name.clone(),
                    email: user.email.clone(),
                    role,
                    joined_at: now,
                });
            }
        }
        self.flush_local().await?;
        Ok(())
    }

    #[cfg(any(test, feature = "server"))]
    pub async fn remove_member(&self, project_id: &str, user_id: u32) -> AppResult<()> {
        {
            let mut st = self.state.write().await;
            // Removing a hosted member also ends their single-paper AI grants.
            #[cfg(feature = "server")]
            st.connections.retain(|a| a.account_version.is_none() || a.user_id != user_id || a.project_id.as_deref() != Some(project_id));
            st.members.retain(|m| {
                !(m.project_id == project_id
                    && m.user_id == user_id
                    && m.role != MemberRole::Owner)
            });
        }
        self.flush_local().await?;
        Ok(())
    }

    // Read only the existing document identities, never load whole manuscripts for history.
    pub async fn writing_paths(&self, id: &str) -> AppResult<HashMap<uuid::Uuid, String>> {
        let header = crate::collab::DOCUMENT_HEADER;
        let mut paths = HashMap::new();
        let mut add = |path: &str, state: &[u8]| {
            if let Some(revision) = state
                .strip_prefix(header)
                .and_then(|b| b.get(..16))
                .and_then(|b| uuid::Uuid::from_slice(b).ok())
            {
                paths.insert(revision, path.to_owned());
            }
        };
        let prefix = format!("{id}::");
        for (key, bytes) in &self.state.read().await.yjs_docs {
            if let Some(path) = key.strip_prefix(&prefix) {
                add(path, bytes);
            }
        }
        Ok(paths)
    }

    pub async fn load_yjs_state(
        &self,
        project_id: &str,
        file_path: &str,
    ) -> AppResult<Option<Vec<u8>>> {
        let st = self.state.read().await;
        Ok(st
            .yjs_docs
            .get(&format!("{project_id}::{file_path}"))
            .cloned())
    }

    pub async fn save_yjs_state(
        &self,
        project_id: &str,
        file_path: &str,
        state_bin: &[u8],
    ) -> AppResult<()> {
        {
            let mut st = self.state.write().await;
            st.yjs_docs
                .insert(format!("{project_id}::{file_path}"), state_bin.to_vec());
        }
        self.flush_local().await?;
        Ok(())
    }

    pub async fn delete_yjs_state(&self, project_id: &str, file_path: &str) -> AppResult<()> {
        self.delete_yjs_files(project_id, &[file_path]).await
    }

    pub async fn delete_yjs_files(&self, project_id: &str, files: &[&str]) -> AppResult<()> {
        if files.is_empty() {
            return Ok(());
        }
        {
            let mut st = self.state.write().await;
            for path in files {
                st.yjs_docs.remove(&format!("{project_id}::{path}"));
            }
        }
        self.flush_local().await?;
        Ok(())
    }

    pub async fn delete_yjs_states_by_prefix(
        &self,
        project_id: &str,
        path_or_dir: &str,
    ) -> AppResult<()> {
        let dir_prefix = format!("{}/", path_or_dir.trim_end_matches('/'));
        {
            let mut st = self.state.write().await;
            let exact = format!("{project_id}::{path_or_dir}");
            let pfx = format!("{project_id}::{dir_prefix}");
            st.yjs_docs
                .retain(|k, _| k != &exact && !k.starts_with(&pfx));
        }
        self.flush_local().await?;
        Ok(())
    }

    pub async fn delete_all_yjs_states(&self, project_id: &str) -> AppResult<()> {
        {
            let mut st = self.state.write().await;
            let pfx = format!("{project_id}::");
            st.yjs_docs.retain(|k, _| !k.starts_with(&pfx));
        }
        self.flush_local().await?;
        Ok(())
    }

    /// On server startup, transition any interrupted `queued`/`running` compile jobs to `failed`.
    pub async fn mark_stale_jobs_failed(&self) -> AppResult<()> {
        let now = Utc::now();
        let mut changed = false;
        {
            let mut st = self.state.write().await;
            for j in st.compile_jobs.iter_mut() {
                if j.status == "queued" || j.status == "running" {
                    j.status = "failed".into();
                    j.raw_log = "服务重启，上次未完成的编译任务已中止".into();
                    j.finished_at = Some(now);
                    changed = true;
                }
            }
        }
        if changed {
            self.flush_local().await?;
        }
        Ok(())
    }

    pub async fn create_snapshot(&self, snap: &Snapshot) -> AppResult<()> {
        {
            let mut st = self.state.write().await;
            st.snapshots.push(snap.clone());
        }
        self.flush_local().await?;
        Ok(())
    }

    pub async fn list_snapshots(&self, project_id: &str) -> AppResult<Vec<Snapshot>> {
        let st = self.state.read().await;
        let mut v: Vec<Snapshot> = st
            .snapshots
            .iter()
            .filter(|s| s.project_id == project_id)
            .cloned()
            .collect();
        v.sort_by(|a, b| {
            b.created_at
                .cmp(&a.created_at)
                .then_with(|| b.id.cmp(&a.id))
        });
        v.truncate(50);
        Ok(v)
    }

    pub async fn get_snapshot(
        &self,
        project_id: &str,
        snap_id: &str,
    ) -> AppResult<Option<Snapshot>> {
        let st = self.state.read().await;
        Ok(st
            .snapshots
            .iter()
            .find(|s| s.project_id == project_id && s.id == snap_id)
            .cloned())
    }

    pub async fn delete_snapshot(
        &self,
        project_id: &str,
        snap_id: &str,
    ) -> AppResult<Option<Snapshot>> {
        let existing = self.get_snapshot(project_id, snap_id).await?;
        let Some(snap) = existing else {
            return Ok(None);
        };
        {
            let mut st = self.state.write().await;
            st.snapshots
                .retain(|s| !(s.project_id == project_id && s.id == snap_id));
        }
        self.flush_local().await?;
        Ok(Some(snap))
    }

    /// Only automatic versions roll off. Manual versions are retained.
    pub async fn prune_auto_snapshots(&self, project_id: &str) -> AppResult<Vec<Snapshot>> {
        const KEEP: usize = 15;
        let to_remove = {
            let mut st = self.state.write().await;
            let mut autos: Vec<Snapshot> = st
                .snapshots
                .iter()
                .filter(|s| s.project_id == project_id && s.trigger_type == "auto_compile")
                .cloned()
                .collect();
            autos.sort_by(|a, b| {
                b.created_at
                    .cmp(&a.created_at)
                    .then_with(|| b.id.cmp(&a.id))
            });
            if autos.len() <= KEEP {
                return Ok(Vec::new());
            }
            let victim: Vec<Snapshot> = autos.into_iter().skip(KEEP).collect();
            let victim_ids: std::collections::HashSet<&str> =
                victim.iter().map(|s| s.id.as_str()).collect();
            st.snapshots
                .retain(|s| !(s.project_id == project_id && victim_ids.contains(s.id.as_str())));
            victim
        };
        if !to_remove.is_empty() {
            self.flush_local().await?;
        }
        Ok(to_remove)
    }

    pub async fn create_compile_job(&self, job: &CompileJob) -> AppResult<()> {
        self.save_compile_job(job, true).await
    }

    pub async fn update_compile_job(&self, job: &CompileJob) -> AppResult<()> {
        self.save_compile_job(job, false).await
    }

    async fn save_compile_job(&self, job: &CompileJob, create: bool) -> AppResult<()> {
        {
            let mut st = self.state.write().await;
            if create {
                st.compile_jobs.push(job.clone());
            } else {
                let j = st
                    .compile_jobs
                    .iter_mut()
                    .find(|j| j.id == job.id)
                    .ok_or_else(|| AppError::NotFound("编译任务已失效".into()))?;
                *j = job.clone();
            }
            if job.status == "success" {
                if let Some(project) = st.projects.get_mut(&job.project_id) {
                    project.last_build_id = Some(job.id.clone());
                }
            }
        }
        self.flush_local().await?;
        Ok(())
    }

    // A preview status check must not fetch and parse the entire TeX log.
    pub async fn has_successful_build(&self, project_id: &str, job_id: &str) -> AppResult<bool> {
        Ok(self
            .state
            .read()
            .await
            .compile_jobs
            .iter()
            .any(|job| job.project_id == project_id && job.id == job_id && job.status == "success"))
    }

    pub async fn get_compile_job(
        &self,
        project_id: &str,
        job_id: &str,
    ) -> AppResult<Option<CompileJob>> {
        let st = self.state.read().await;
        Ok(st
            .compile_jobs
            .iter()
            .find(|j| j.project_id == project_id && j.id == job_id)
            .cloned())
    }

    pub async fn list_compile_jobs(&self, project_id: &str) -> AppResult<Vec<CompileJob>> {
        let st = self.state.read().await;
        let mut v: Vec<CompileJob> = st
            .compile_jobs
            .iter()
            .filter(|j| j.project_id == project_id)
            .cloned()
            .collect();
        v.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        v.truncate(20);
        Ok(v)
    }

    pub async fn connect_agent(&self, link: &AgentConnection) -> AppResult<()> {
        self.state.write().await.connections.push(link.clone());
        self.flush_local().await?;
        Ok(())
    }

    pub async fn set_agent_name(&self, hash: &str, name: &str) -> AppResult<()> {
        let mut st = self.state.write().await;
        let Some(link) = st.connections.iter_mut().find(|c| c.token_hash == hash) else {
            return Ok(());
        };
        if link.name == name {
            return Ok(());
        }
        link.name = name.into();
        drop(st);
        self.flush_local().await?;
        Ok(())
    }

    pub async fn agent_by_hash(&self, hash: &str) -> AppResult<Option<AgentConnection>> {
        let now = Utc::now().naive_utc();
        Ok(self
            .state
            .read()
            .await
            .connections
            .iter()
            .find(|a| a.token_hash == hash && a.expires_at > now)
            .cloned())
    }

    pub async fn agent_connections(&self, uid: u32) -> AppResult<Vec<AgentConnection>> {
        let now = Utc::now().naive_utc();
        Ok(self
            .state
            .read()
            .await
            .connections
            .iter()
            .rev()
            .filter(|a| a.user_id == uid && a.expires_at > now)
            .cloned()
            .collect())
    }

    pub async fn revoke_agent(&self, uid: u32, id: &str) -> AppResult<bool> {
        Ok({
            let mut st = self.state.write().await;
            let n = st.connections.len();
            st.connections.retain(|a| a.id != id || a.user_id != uid);
            let removed = n != st.connections.len();
            drop(st);
            if removed {
                self.flush_local().await?;
            }
            removed
        })
    }

    pub async fn token_identity(
        &self,
        uid: u32,
        scope: Option<String>,
    ) -> AppResult<Option<AuthUser>> {
        let (email, display_name) = {
            let st = self.state.read().await;
            if let Some(u) = st.users.get(&uid) {
                (u.email.clone(), u.display_name.clone())
            } else if let Some(m) = st.members.iter().find(|m| m.user_id == uid) {
                (m.email.clone(), m.display_name.clone())
            } else {
                (String::new(), format!("用户#{uid}"))
            }
        };
        Ok(Some(AuthUser {
            id: uid,
            email,
            display_name,
            is_admin: false,
            via_agent: true,
            token_project_scope: scope,
        }))
    }

    pub async fn get_admin_stats(&self) -> AppResult<(i64, i64, i64)> {
        let st = self.state.read().await;
        Ok((
            st.users.len() as i64,
            st.projects.len() as i64,
            st.compile_jobs.len() as i64,
        ))
    }
}
