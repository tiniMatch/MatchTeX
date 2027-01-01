use crate::auth::{
    build_me_response, require_auth, sha256_hex,
};
use crate::compiler::synctex::{count_project_words, forward_search, inverse_search};
use crate::error::{ok_json, AppError, AppResult};
use crate::fs_utils::{
    build_file_tree, copy_dir_recursive, EntryPoint, dir_size_bytes, extract_zip_safely,
    filename_latex_warning, is_safe_inline_raster, is_text_file, normalize_rel_path,
    resolve_under_root, validate_safe_id, workspace_hash, write_bytes_atomic,
};
use crate::models::{AuthUser, EditorPrefs, MemberRole, Project};
use crate::snapshots::{
    create_snapshot_locked, install_staged_locked, TempDirGuard,
    create_project_snapshot,
    delete_project_snapshot, diff_snapshot_vs_current,
    restore_project_snapshot, ProofOptions,
};
use crate::state::AppState;
use crate::templates::{instantiate_template, list_templates};
use axum::body::Bytes;
use axum::extract::{Multipart, Path as AxumPath, Query, State, WebSocketUpgrade};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use chrono::Utc;
use serde::Deserialize;
use serde_json::json;

pub fn api_router() -> Router<AppState> {
    let papers = Router::new()
        .route("/projects/:id/synctex/inverse", get(synctex_inverse))
        .route("/projects/:id/synctex/forward", get(synctex_forward))
        .route("/projects/:id/file", get(read_file))
        .route("/projects/:id/snapshots", get(list_snapshots))
        .route("/projects/:id/proofs", post(create_proof).get(proof_status))
        .route("/projects/:id/proofs/:proof_id", get(review_proof))
        .route("/projects/:id/proofs/:proof_id/pdf", get(show_proof))
        .route("/projects/:id/wordcount", get(project_wordcount))
        .route("/projects/:id/compile/jobs", get(list_compile_jobs))
        .route("/projects/:id/file/raw", get(serve_raw_file))
        .route("/projects/:id/files", get(get_file_tree))
        .route("/templates", get(get_templates))
        .route("/projects", get(list_projects).post(create_project))
        .route("/projects/import-zip", post(import_project_zip))
        .route("/projects/:id/export-zip", get(export_project_zip))
        .route("/projects/:id/proofs/:proof_id/apply", post(apply_proof))
        .route("/projects/:id/compile", post(trigger_compile))
        .route("/projects/:id/compile/jobs/:job_id", get(get_compile_job))
        .route("/projects/:id/compile/jobs/:job_id/source", get(build_source_state))
        .route("/projects/:id/compile/jobs/:job_id/backup", get(backup_build))
        .route("/projects/:id/pdf", get(serve_latest_pdf))
        .route("/projects/:id", get(get_project));
    Router::new()
        // Health & user profile
        .route("/health", get(health))
        .route("/me", get(get_me).patch(update_me))
        // Projects CRUD
        .route(
            "/projects/:id",
            axum::routing::patch(update_project).delete(delete_project),
        )
        .route("/projects/:id/duplicate", post(duplicate_project))
        // Files & uploads
        .route(
            "/projects/:id/file",
            axum::routing::put(save_file)
                .post(create_file_or_dir)
                .delete(delete_file_or_dir),
        )
        .route("/projects/:id/file/rename", post(rename_file_or_dir))
        .route("/projects/:id/file/revision", get(file_revision))
        .route("/projects/:id/upload", post(upload_files))
        // Compilation, PDF, SyncTeX, Wordcount
        .route("/projects/:id/compile/cancel", post(cancel_compile))
        .route("/projects/:id/presence", get(project_presence))
        // Snapshots
        .route(
            "/projects/:id/snapshots",
            post(create_snapshot),
        )
        .route("/projects/:id/writing-history", get(writing_history))
        .route(
            "/projects/:id/snapshots/:snap_id",
            delete(delete_snapshot),
        )
        .route("/projects/:id/snapshots/:snap_id/diff", get(diff_snapshot))
        .route(
            "/projects/:id/snapshots/:snap_id/restore",
            post(restore_snapshot),
        )
        // Admin status
        .route("/admin/status", get(admin_status))
        .route_layer(axum::middleware::from_fn(crate::agent::reject_device))
        .merge(papers)
        .merge(crate::agent::router())
}

pub fn ws_router() -> Router<AppState> {
    Router::new().route("/ws/collab/:project_id", get(ws_collab_handler))
        .route_layer(axum::middleware::from_fn(crate::agent::reject_device))
}

async fn health(State(state): State<AppState>) -> impl IntoResponse {
    let (running, queued, max_conc) = state.compiler.stats();
    ok_json(json!({
        "status": "ok",
        "service": "MatchTeX",
        "compiler": {
            "running": running,
            "queued": queued,
            "max_concurrency": max_conc,
        }
    }))
}

pub(crate) async fn require_browser_auth(
    headers: &HeaderMap,
    state: &AppState,
) -> AppResult<AuthUser> {
    let user = require_auth(headers, &state.cfg, &state.store).await?;
    if user.via_agent {
        return Err(AppError::Forbidden(
            "请在微光网页中完成此操作".into(),
        ));
    }
    Ok(user)
}

async fn get_me(State(state): State<AppState>, headers: HeaderMap) -> AppResult<impl IntoResponse> {
    let user = require_browser_auth(&headers, &state).await?;
    let me = build_me_response(&user, &state.store).await?;
    Ok(ok_json(me))
}

#[derive(Deserialize)]
struct UpdateMeReq {
    theme_pref: Option<String>,
    editor_prefs: Option<EditorPrefs>,
}

async fn update_me(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<UpdateMeReq>,
) -> AppResult<impl IntoResponse> {
    let user = require_browser_auth(&headers, &state).await?;
    let theme = req.theme_pref.map(|t| match t.as_str() {
        "dark" | "matchlight" => t,
        _ => "light".into(),
    });
    state
        .store
        .update_user_prefs(user.id, theme, req.editor_prefs)
        .await?;
    let me = build_me_response(&user, &state.store).await?;
    Ok(ok_json(me))
}

async fn get_templates(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> AppResult<impl IntoResponse> {
    let _user = crate::agent::library_user(&headers, &state).await?;
    let list = list_templates(&state.cfg.templates_path())?;
    Ok(ok_json(list))
}

// ---- Authorization helpers (local user / paired Agent + explicit project membership only) ----

pub(crate) struct ProjectAccess {
    pub(crate) user: AuthUser,
    role: MemberRole,
    project: Project,
}

pub(crate) async fn resolve_access(
    state: &AppState,
    headers: &HeaderMap,
    project_id: &str,
    require_edit: bool,
    require_owner: bool,
) -> AppResult<ProjectAccess> {
    // 1. Authenticate FIRST so unauthenticated callers cannot probe whether a project ID exists.
    let user = require_auth(headers, &state.cfg, &state.store).await?;

    // 2. Check the scope of a paired Agent before looking up the project.
    if let Some(ref scope_pid) = user.token_project_scope {
        if scope_pid != project_id {
            return Err(AppError::Forbidden(
                "此 AI 连接只能访问获授权的论文".into(),
            ));
        }
    }
    if user.via_agent && require_owner {
        return Err(AppError::Forbidden(
            "AI 连接不能删除项目".into(),
        ));
    }

    // 3. Enforce explicit project membership.
    let Some(role) = state.store.get_member_role(project_id, user.id).await? else {
        return Err(AppError::Forbidden(
            "当前连接无法访问此论文".into(),
        ));
    };

    let project = state
        .store
        .get_project(project_id)
        .await?
        .ok_or_else(|| AppError::NotFound("项目不存在".into()))?;

    if user.via_agent && user.token_project_scope.is_none() && project.owner_id != user.id {
        return Err(AppError::Forbidden("连接仅可访问本人创建的项目".into()));
    }
    if require_owner && !role.is_owner() {
        return Err(AppError::Forbidden("仅项目创建者可执行此操作".into()));
    }
    if require_edit && !role.can_edit() {
        return Err(AppError::Forbidden("当前为只读权限，无法修改项目".into()));
    }

    Ok(ProjectAccess {
        user,
        role,
        project,
    })
}

fn generate_project_id() -> String {
    // 12-char pure ASCII lowercase alphanumeric ID (safe for Windows paths & URLs)
    format!("p{}", &uuid::Uuid::new_v4().simple().to_string()[..11])
}

// ---- Projects endpoints ----

async fn list_projects(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> AppResult<impl IntoResponse> {
    let user = crate::agent::library_user(&headers, &state).await?;
    let mut projects = state.store.list_projects_for_user(user.id).await?;
    if user.via_agent { projects.retain(|p| p.owner_id == user.id); }
    let root = state.cfg.workspaces_dir();
    let list = tokio::task::spawn_blocking(move || projects.iter()
        .map(|p| crate::paper_name::describe(&root, p)).collect::<Vec<_>>())
        .await.map_err(anyhow::Error::from)?;
    Ok(ok_json(list))
}

#[derive(Deserialize)]
struct CreateProjectReq {
    title: String,
    #[serde(default)]
    description: String,
    template_code: Option<String>,
}

async fn create_project(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CreateProjectReq>,
) -> AppResult<impl IntoResponse> {
    let user = crate::agent::library_user(&headers, &state).await?;
    let title = req.title.trim();
    if title.is_empty() || title.chars().count() > 100 {
        return Err(AppError::BadRequest("项目名称不能为空且不超过 100 字".into()));
    }

    let proj_id = generate_project_id();
    let ws_dir = state.cfg.workspaces_dir().join(&proj_id);
    let tpl_code = req
        .template_code
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "blank-zh".into());

    std::fs::create_dir(&ws_dir)?;
    let meta = match instantiate_template(&state.cfg.templates_path(), &tpl_code, &ws_dir) {
        Ok(meta) => meta,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&ws_dir);
            return Err(e);
        }
    };

    let storage_bytes = dir_size_bytes(&ws_dir) as i64;
    let now = Utc::now();
    let mut project = Project {
        id: proj_id,
        title: title.to_string(),
        description: req.description.trim().to_string(),
        owner_id: user.id,
        compiler: meta.compiler,
        main_file: meta.main_file,
        template_code: Some(tpl_code),
        storage_bytes,
        last_build_id: None,
        is_archived: false,
        created_at: now,
        updated_at: now,
        role: Some(MemberRole::Owner),
        member_count: 1,
    };

    if let Err(e) = state.store.create_project(&project, &user).await {
        let _ = std::fs::remove_dir_all(&ws_dir);
        return Err(e);
    }
    project.role = Some(MemberRole::Owner);
    Ok(ok_json(project))
}

// Prefer an actual document over a chapter that happens to be called main.tex.
// Explicit settings from a MatchTeX export are handled before this heuristic.
fn import_entry(root: &std::path::Path, files: &[String]) -> AppResult<(String,String)> {
    let mut candidates = Vec::new();
    for name in files.iter().filter(|n| n.to_ascii_lowercase().ends_with(".tex")) {
        let source = std::fs::read_to_string(root.join(name)).unwrap_or_default();
        let mut class = false;
        let mut document = false;
        let mut engine = None;
        for line in source.trim_start_matches('\u{feff}').lines().map(str::trim_start) {
            if let Some(comment)=line.strip_prefix('%') {
                if let Some((key,value))=comment.to_ascii_lowercase().split_once('=') {
                    if key.split_whitespace().collect::<String>()=="!texprogram" &&
                        matches!(value.trim(),"lualatex"|"pdflatex"|"xelatex") {
                        engine=Some(value.trim().to_owned());
                    }
                }
                continue;
            }
            class |= line.starts_with(r"\documentclass");
            if line.split('%').next().unwrap().contains(r"\begin{document}") {
                document = true;
                break;
            }
        }
        let score=(document && class, document, class, name.eq_ignore_ascii_case("main.tex"),
            std::cmp::Reverse(name.matches('/').count()), std::cmp::Reverse(name));
        candidates.push((score,name,engine));
    }
    candidates.into_iter().max_by_key(|c|c.0)
        .map(|(_,n,e)|(n.to_owned(),e.unwrap_or_else(||"xelatex".into())))
        .ok_or_else(||AppError::BadRequest("压缩包中没有找到 .tex 论文文件".into()))
}

async fn import_project_zip(
    State(state): State<AppState>,
    headers: HeaderMap,
    mut multipart: Multipart,
) -> AppResult<impl IntoResponse> {
    let user = crate::agent::library_user(&headers, &state).await?;
    let mut title = String::new();
    let mut zip_bytes: Option<Vec<u8>> = None;
    let mut selected_main = None;
    let mut materials = Vec::new();

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| AppError::BadRequest(format!("解析上传表单失败: {e}")))?
    {
        let name = field.name().unwrap_or("").to_string();
        if name == "title" {
            title = field.text().await.unwrap_or_default().trim().to_string();
        } else if name == "main_file" {
            selected_main = Some(field.text().await.map_err(|_| AppError::BadRequest("无法读取主稿名称".into()))?);
        } else if name == "material" {
            let filename = field.file_name().unwrap_or("").to_owned();
            if filename.is_empty() || filename.contains(['/', '\\']) {
                return Err(AppError::BadRequest("资料文件名无效".into()));
            }
            let data = field.bytes().await.map_err(|_| AppError::BadRequest("读取资料失败".into()))?;
            materials.push((filename, data));
        } else if name == "file" {
            if title.is_empty() {
                if let Some(fname) = field.file_name() {
                    title = fname
                        .strip_suffix(".zip")
                        .or_else(|| fname.strip_suffix(".ZIP"))
                        .unwrap_or(fname)
                        .to_string();
                }
            }
            let bytes = field
                .bytes()
                .await
                .map_err(|e| AppError::BadRequest(format!("读取上传文件失败: {e}")))?;
            let max_upload = (state.cfg.compiler.max_upload_mb * 1024 * 1024) as usize;
            if bytes.len() > max_upload {
                return Err(AppError::QuotaExceeded(format!(
                    "上传文件超过 {} MB 上限",
                    state.cfg.compiler.max_upload_mb
                )));
            }
            zip_bytes = Some(bytes.to_vec());
        }
    }

    let bytes = zip_bytes.ok_or_else(|| AppError::BadRequest("请上传 ZIP 压缩包".into()))?;
    if title.is_empty() {
        let cst = chrono::FixedOffset::east_opt(8 * 3600).unwrap();
        title = format!("导入项目 {}", Utc::now().with_timezone(&cst).format("%m-%d %H:%M"));
    }

    let proj_id = generate_project_id();
    let staging_dir = state
        .cfg
        .workspaces_dir()
        .join(format!("{proj_id}.import.staging"));
    let ws_dir = state.cfg.workspaces_dir().join(&proj_id);
    let max_bytes = state.cfg.compiler.max_project_mb * 1024 * 1024;
    let (bytes,entry,expected)=crate::fs_utils::import_source(&bytes,max_bytes)?;
    let root=if entry.is_some() {crate::fs_utils::ZipRoot::Exact} else {crate::fs_utils::ZipRoot::Import};
    let _cleanup=crate::snapshots::TempDirGuard(staging_dir.clone());
    let mut extracted = match extract_zip_safely(&bytes, &staging_dir, max_bytes, root) {
        Ok(list) => list,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&staging_dir);
            return Err(e);
        }
    };
    if let Some(hash)=expected {
        if workspace_hash(&staging_dir)?!=hash {
            return Err(AppError::Conflict("备份中的源文件与排版记录不符，已停止导入".into()));
        }
    }
    let (main_file,compiler)=if let Some(saved)=entry {
        saved.validate(&staging_dir)?;
        (saved.main_file,saved.compiler)
    } else {
        // Limit entry discovery to the selected member, including its TeX engine directive.
        if let Some(name) = selected_main {
            extracted.retain(|path| *path == name);
            if extracted.is_empty() {
                return Err(AppError::BadRequest("工程中找不到所选主稿".into()));
            }
        }
        import_entry(&staging_dir, &extracted)?
    };
    // Select the entry and verify any build manifest before attaching uncompiled originals.
    if !materials.is_empty() {
        let mut size = dir_size_bytes(&staging_dir);
        for (name, data) in materials {
            size += data.len() as u64;
            if size > max_bytes {
                return Err(AppError::QuotaExceeded("工程与资料总量超出限制".into()));
            }
            let (_, dest) = resolve_under_root(&staging_dir, &format!("资料/{name}"))?;
            if dest.exists() {
                return Err(AppError::Conflict(format!("工程中已有同名资料：{name}")));
            }
            write_bytes_atomic(&dest, &data)?;
        }
    }
    if let Err(e) = std::fs::rename(&staging_dir, &ws_dir) {
        let _ = std::fs::remove_dir_all(&staging_dir);
        return Err(e.into());
    }

    let now = Utc::now();
    let project = Project {
        id: proj_id,
        title,
        description: String::new(),
        owner_id: user.id,
        compiler,
        main_file,
        template_code: None,
        storage_bytes: dir_size_bytes(&ws_dir) as i64,
        last_build_id: None,
        is_archived: false,
        created_at: now,
        updated_at: now,
        role: Some(MemberRole::Owner),
        member_count: 1,
    };
    state.store.create_project(&project, &user).await?;
    Ok(ok_json(project))
}

async fn get_project(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
) -> AppResult<impl IntoResponse> {
    let mut access = resolve_access(&state, &headers, &id, false, false).await?;
    access.project.role = Some(access.role);
    Ok(ok_json(crate::paper_name::describe(&state.cfg.workspaces_dir(), &access.project)))
}

#[derive(Deserialize)]
struct UpdateProjectReq {
    expected: Option<EntryPoint>,
    title: Option<String>,
    description: Option<String>,
    compiler: Option<String>,
    main_file: Option<String>,
    is_archived: Option<bool>,
}

async fn update_project(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
    Json(req): Json<UpdateProjectReq>,
) -> AppResult<impl IntoResponse> {
    let access = resolve_access(&state, &headers, &id, true, false).await?;
    if req.is_archived.is_some() && !access.role.is_owner() {
        return Err(AppError::Forbidden("仅创建者可以归档论文".into()));
    }
    let compiler = req.compiler.map(|c| match c.as_str() {
        "pdflatex" => "pdflatex".to_string(),
        "lualatex" => "lualatex".to_string(),
        _ => "xelatex".to_string(),
    });
    let main_file = match req.main_file {
        Some(mf) => {
            let norm = normalize_rel_path(&mf)?;
            if norm.starts_with('-') {
                return Err(AppError::BadRequest("主文件名不能以 '-' 开头".into()));
            }
            Some(norm)
        }
        None => None,
    };
    let _guard = state.collab.lock_project(&id).await;
    if let Some(expected) = req.expected {
        let current=state.store.get_project(&id).await?.ok_or_else(||AppError::NotFound("项目不存在".into()))?;
        if current.main_file!=expected.main_file || current.compiler!=expected.compiler {
            return Err(AppError::Conflict("论文的排版设置已变化，请重新打开设置核对。".into()));
        }
    }
    if let Some(main)=&main_file {
        let (_,file)=resolve_under_root(&state.cfg.workspaces_dir().join(&id),main)?;
        if !file.is_file() {return Err(AppError::BadRequest("请选择已有的主稿文件".into()))}
    }
    state
        .store
        .update_project(&id, req.title, req.description, compiler, main_file, req.is_archived)
        .await?;
    state.collab.notify(&id,None,None);
    let mut updated = state
        .store
        .get_project(&id)
        .await?
        .ok_or_else(|| AppError::NotFound("项目不存在".into()))?;
    // CRITICAL: Preserve caller's role in PATCH response so frontend canEdit keeps the editor writable.
    updated.role = Some(access.role);
    Ok(ok_json(crate::paper_name::describe(&state.cfg.workspaces_dir(), &updated)))
}

async fn delete_project(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
) -> AppResult<impl IntoResponse> {
    resolve_access(&state, &headers, &id, true, true).await?;
    let _guard = state.collab.lock_project(&id).await;
    state.compiler.clear_cache(&id).await?;
    state.collab.invalidate_project(&id);
    state.store.delete_project(&id).await?;

    for dir in [
        state.cfg.workspaces_dir().join(&id),
        state.cfg.builds_dir().join(&id),
        state.cfg.artifacts_dir().join(&id),
        state.cfg.snapshots_dir().join(&id),
    ] {
        if dir.exists() {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
    Ok(ok_json(json!({ "deleted": true })))
}

async fn duplicate_project(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
) -> AppResult<impl IntoResponse> {
    let access = resolve_access(&state, &headers, &id, false, false).await?;
    let user = access.user;
    if user.via_agent {
        return Err(AppError::Forbidden("AI 连接不能复制项目".into()));
    }
    let _guard=state.collab.lock_project(&id).await;

    let projects = state.store.list_projects_for_user(user.id).await?;
    let new_id = generate_project_id();
    let src_ws = state.cfg.workspaces_dir().join(&id);
    let dst_ws = state.cfg.workspaces_dir().join(&new_id);
    copy_dir_recursive(&src_ws, &dst_ws)?;

    let now = Utc::now();
    let name = &access.project.title;
    let mut title = format!("{}（副本）", name.chars().take(96).collect::<String>());
    let mut index = 1;
    while projects.iter().any(|p| p.title == title) {
        index += 1;
        let suffix = format!("（副本 {index}）");
        title = format!("{}{suffix}", name.chars().take(100 - suffix.chars().count()).collect::<String>());
    }
    let new_proj = Project {
        id: new_id,
        title,
        description: access.project.description,
        owner_id: user.id,
        compiler: access.project.compiler,
        main_file: access.project.main_file,
        template_code: access.project.template_code,
        storage_bytes: dir_size_bytes(&dst_ws) as i64,
        last_build_id: None,
        is_archived: false,
        created_at: now,
        updated_at: now,
        role: Some(MemberRole::Owner),
        member_count: 1,
    };
    state.store.create_project(&new_proj, &user).await?;
    Ok(ok_json(new_proj))
}

async fn export_project_zip(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
) -> AppResult<Response> {
    resolve_access(&state, &headers, &id, false, false).await?;
    let _guard = state.collab.lock_project(&id).await;
    let ws_dir = state.cfg.workspaces_dir().join(&id);
    // A new proof commonly changes just one local .tex file. Don't re-zip
    // and download every figure when nobody has changed the online project.
    let previous = headers.get(header::IF_NONE_MATCH).cloned();
    let project=state.store.get_project(&id).await?.ok_or_else(||AppError::NotFound("项目不存在".into()))?;
    let entry=EntryPoint::project(&project);
    let (base_hash, etag, bytes) = tokio::task::spawn_blocking(move || {
        let hash = workspace_hash(&ws_dir)?;
        // The ZIP includes the entry and engine. Keep the file-only base for patches.
        let tag = sha256_hex(&format!("{hash}\0{}\0{}", entry.main_file, entry.compiler));
        let etag = format!("\"{tag}\"");
        let unchanged = previous.is_some_and(|v| v == etag);
        let zip = if unchanged { None } else { Some(crate::fs_utils::zip_build_source(&ws_dir,&entry)?) };
        Ok::<_, AppError>((hash, etag, zip))
    }).await.map_err(anyhow::Error::from)??;
    state.collab.remember_source_locked(&id, &base_hash);

    let Some(bytes) = bytes else {
        return Ok((StatusCode::NOT_MODIFIED, [(header::ETAG, etag)]).into_response());
    };
    let name = crate::paper_name::read(&state.cfg.workspaces_dir().join(&id), &project.main_file);
    let zip_name = format!("{}.zip", crate::paper_name::filename(name.as_deref().unwrap_or(&project.title)));
    let safe_name = urlencoding::encode(&zip_name);

    Ok((
        StatusCode::OK,
        [
            (header::HeaderName::from_static("x-matchtex-base"), base_hash),
            (header::ETAG, etag),
            (header::CONTENT_TYPE, "application/zip".to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"project.zip\"; filename*=UTF-8''{safe_name}"),
            ),
            (header::CACHE_CONTROL, "no-store".to_string()),
        ],
        bytes,
    )
        .into_response())
}

// ---- Private trials and reviewable proofs ----

async fn read_proof_upload(mut multipart: Multipart, max_mb: u64) -> AppResult<(Option<Bytes>, ProofOptions)> {
    let mut upload = None;
    let mut options = ProofOptions::default();
    while let Some(field) = multipart.next_field().await
        .map_err(|e| AppError::BadRequest(format!("读取上传数据失败: {e}")))?
    {
        let name = field.name().unwrap_or_default().to_owned();
        if name == "file" {
            if upload.is_some() {
                return Err(AppError::BadRequest("多文件请按项目相对路径合成一个 ZIP".into()));
            }
            let data = field.bytes().await
                .map_err(|e| AppError::BadRequest(format!("读取上传文件失败: {e}")))?;
            if data.len() as u64 > max_mb * 1024 * 1024 {
                return Err(AppError::QuotaExceeded(format!("上传文件超过 {max_mb} MB 限制")));
            }
            upload = Some(data);
            continue;
        }
        let text = field.text().await.map_err(|_| AppError::BadRequest("无法读取试排选项".into()))?;
        let value = text.trim();
        match name.as_str() {
            "path" => options.path = Some(normalize_rel_path(value)?),
            "main_file" => options.main_file = Some(normalize_rel_path(value)?),
            "compiler" => options.compiler = Some(value.to_owned()),
            "base_hash" => options.base_hash = value.to_owned(),
            _ => return Err(AppError::BadRequest(format!("未知试排选项：{name}"))),
        }
    }
    if options.path.is_some() && upload.is_none() {
        return Err(AppError::BadRequest("请提供指定路径的文件".into()));
    }
    Ok((upload, options))
}

async fn proof_status(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
) -> AppResult<impl IntoResponse> {
    let access = resolve_access(&state, &headers, &id, true, false).await?;
    let status = state.proofs.status(&state, &access.project, access.user.id).await?;
    Ok(([(header::CACHE_CONTROL, "no-store")], ok_json(status)))
}

async fn review_proof(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath((id, proof_id)): AxumPath<(String, String)>,
) -> AppResult<impl IntoResponse> {
    let access = resolve_access(&state, &headers, &id, true, false).await?;
    let proof = state.proofs.get(&id, access.user.id, &proof_id)?;
    let review = proof.review(&state, &access.project).await?;
    Ok(([(header::CACHE_CONTROL, "no-store")], ok_json(review)))
}

async fn show_proof(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath((id, proof_id)): AxumPath<(String, String)>,
) -> AppResult<Response> {
    let access = resolve_access(&state, &headers, &id, false, false).await?;
    let bytes = state.proofs.pdf(&id, access.user.id, &proof_id)?;
    Ok(([(header::CONTENT_TYPE,"application/pdf"), (header::CACHE_CONTROL,"no-store"),
        (header::CONTENT_DISPOSITION,"inline; filename=proof.pdf")], bytes).into_response())
}

async fn apply_proof(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath((id, proof_id)): AxumPath<(String, String)>,
) -> AppResult<impl IntoResponse> {
    let access = resolve_access(&state, &headers, &id, true, false).await?;
    let proof = state.proofs.get(&id, access.user.id, &proof_id)?;
    // A network disconnect must not abort publication between installing the
    // workspace and registering the corresponding artifact.
    let data = tokio::spawn(async move { proof.apply(&state, &access.user).await })
        .await.map_err(anyhow::Error::from)??;
    Ok(ok_json(data))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProofQuery {
    keep: Option<bool>,
}

async fn create_proof(
    Query(q): Query<ProofQuery>,
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
    multipart: Multipart,
) -> AppResult<impl IntoResponse> {
    let access = resolve_access(&state, &headers, &id, true, false).await?;
    let (bytes, opts) = read_proof_upload(multipart, state.cfg.compiler.max_project_mb).await?;
    let archive = crate::snapshots::proof_project_zip(
        state, access.project, access.user.id, bytes, opts, q.keep.unwrap_or(true),
    ).await?;
    Ok(([(header::CONTENT_TYPE, "application/zip"), (header::CACHE_CONTROL, "no-store")], archive))
}

// ---- Files & Uploads ----

async fn get_file_tree(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
) -> AppResult<impl IntoResponse> {
    let access = resolve_access(&state, &headers, &id, false, false).await?;
    let ws_dir = state.cfg.workspaces_dir().join(&id);
    let _guard = state.collab.lock_project(&id).await;
    let base = if access.user.via_agent {
        Some(state.collab.refresh_source_hash_locked(&id).await?)
    } else { None };
    let tree = build_file_tree(&ws_dir)?;
    let storage_bytes = dir_size_bytes(&ws_dir);
    let quota_bytes = state.cfg.compiler.max_project_mb * 1024 * 1024;
    Ok(ok_json(json!({
        "tree": tree,
        "base_hash": base,
        "storage_bytes": storage_bytes,
        "quota_bytes": quota_bytes,
    })))
}

#[derive(Deserialize)]
struct FilePathQuery {
    path: String,
    #[serde(default)]
    download: Option<bool>,
}

async fn file_revision(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
    Query(q): Query<FilePathQuery>,
) -> AppResult<impl IntoResponse> {
    resolve_access(&state, &headers, &id, false, false).await?;
    let path = normalize_rel_path(&q.path)?;
    let revision = state.collab.revision(&id, &path).await?;
    Ok(ok_json(json!({ "revision": revision.to_string() })))
}

async fn read_file(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
    Query(q): Query<FilePathQuery>,
) -> AppResult<impl IntoResponse> {
    resolve_access(&state, &headers, &id, false, false).await?;
    let _guard = state.collab.lock_project(&id).await;

    let ws_dir = state.cfg.workspaces_dir().join(&id);
    let (norm, full) = resolve_under_root(&ws_dir, &q.path)?;
    if !full.is_file() {
        return Err(AppError::NotFound(format!("文件不存在: {norm}")));
    }
    if !is_text_file(&norm) {
        return Ok(ok_json(json!({
            "path": norm,
            "is_text": false,
            "content": "",
            "size": std::fs::metadata(&full)?.len(),
        })));
    }
    let content = std::fs::read_to_string(&full)
        .map_err(|_| AppError::BadRequest("该文件不是有效的 UTF-8 文本文件".into()))?;
    Ok(ok_json(json!({
        "path": norm,
        "is_text": true,
        "content": content,
    })))
}

#[derive(Deserialize)]
struct HistoryQuery {
    session: Option<String>,
    index: Option<usize>,
}
async fn writing_history(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
    Query(query): Query<HistoryQuery>,
) -> AppResult<impl IntoResponse> {
    resolve_access(&state, &headers, &id, true, false).await?;
    let dir=state.cfg.snapshots_dir().join(&id).join("writing");
    let _guard=state.collab.lock_project(&id).await;
    let paths=state.store.writing_paths(&id).await?;
    let Some(session)=query.session else { return Ok(ok_json(crate::recovery::list(&dir,&paths)?)) };
    let session=uuid::Uuid::parse_str(&session).map_err(|_|AppError::BadRequest("记录编号无效".into()))?;
    let mut version=tokio::task::spawn_blocking(move ||crate::recovery::read(&dir,session,query.index))
        .await.map_err(anyhow::Error::from)??;
    let Some((revision,path))=version.revision.and_then(|r|paths.get(&r).map(|p|(r,p))) else {
        return Ok(ok_json(json!({"version":version,"base":null,"identical":false})));
    };
    version.path.clone_from(path);
    let (_,file)=resolve_under_root(&state.cfg.workspaces_dir().join(id),path)?;
    let current=std::fs::read_to_string(file).ok();
    Ok(ok_json(json!({"version":version,"base":current.as_deref().map(|s|format!("{revision}:{}",sha256_hex(s))),
        "identical":current.as_ref()==Some(&version.content)})))
}

#[derive(Deserialize)]
struct SaveFileReq {
    base: Option<String>,
    path: String,
    content: String,
}

async fn save_file(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
    Json(req): Json<SaveFileReq>,
) -> AppResult<impl IntoResponse> {
    let user=resolve_access(&state, &headers, &id, true, false).await?.user;
    let _guard = state.collab.lock_workspace_edit(&id).await;
    let ws_dir = state.cfg.workspaces_dir().join(&id);
    let (norm, full) = resolve_under_root(&ws_dir, &req.path)?;
    let max_project = state.cfg.compiler.max_project_mb * 1024 * 1024;
    let existing_len = full.metadata().map(|m| m.len()).unwrap_or(0);
    let new_len = req.content.len() as u64;
    let cur_total = dir_size_bytes(&ws_dir);
    if cur_total.saturating_sub(existing_len) + new_len > max_project {
        return Err(AppError::QuotaExceeded(format!(
            "项目空间超过 {} MB 配额上限",
            state.cfg.compiler.max_project_mb
        )));
    }
    if let Some(base) = req.base {
        let (revision,hash)=match base.split_once(':') {
            Some((r,h)) => (Some(r),h),
            None => (None,base.as_str()),
        };
        if let Some(r)=revision {
            let paths=state.store.writing_paths(&id).await?;
            if uuid::Uuid::parse_str(r).ok().and_then(|id|paths.get(&id))!=Some(&norm) {
                return Err(AppError::Conflict("原文件已移动或替换，请重新打开写作记录".into()));
            }
        }
        if std::fs::read_to_string(&full).ok().map(|s|sha256_hex(&s)).as_deref()!=Some(hash) {
            return Err(AppError::Conflict("文件已变化，请重新查看历史再恢复".into()));
        }
    }
    // Evict stale Yjs room & DB snapshot BEFORE writing so live WS cannot overwrite REST save!
    if full.is_file() {
        if std::fs::read(&full)?==req.content.as_bytes() {return Ok(ok_json(json!({"path":norm,"saved":true})))}
        create_snapshot_locked(&state,&id,user.id,&user.display_name,format!("替换前 · {norm}"),"auto_compile").await?;
    }
    state.collab.invalidate_file(&id, &norm);
    state.store.delete_yjs_state(&id, &norm).await?;
    write_bytes_atomic(&full, req.content.as_bytes())?;
    state.collab.notify(&id,None,None);
    let size = dir_size_bytes(&ws_dir) as i64;
    state.store.touch_project(&id, Some(size)).await?;
    Ok(ok_json(json!({ "path": norm, "saved": true })))
}

#[derive(Deserialize)]
struct CreateEntryReq {
    path: String,
    kind: String, // "file" | "dir"
    #[serde(default)]
    content: String,
}

async fn create_file_or_dir(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
    Json(req): Json<CreateEntryReq>,
) -> AppResult<impl IntoResponse> {
    resolve_access(&state, &headers, &id, true, false).await?;
    let _guard = state.collab.lock_workspace_edit(&id).await;
    let ws_dir = state.cfg.workspaces_dir().join(&id);
    let (norm, full) = resolve_under_root(&ws_dir, &req.path)?;
    if full.exists() {
        return Err(AppError::Conflict(format!("已存在同名文件或目录: {norm}")));
    }
    let max_project = state.cfg.compiler.max_project_mb * 1024 * 1024;
    if dir_size_bytes(&ws_dir) + req.content.len() as u64 > max_project {
        return Err(AppError::QuotaExceeded(format!(
            "项目空间超过 {} MB 配额上限",
            state.cfg.compiler.max_project_mb
        )));
    }
    if req.kind == "dir" {
        std::fs::create_dir_all(&full)?;
    } else {
        write_bytes_atomic(&full, req.content.as_bytes())?;
    }
    let size = dir_size_bytes(&ws_dir) as i64;
    state.store.touch_project(&id, Some(size)).await?;
    state.collab.notify(&id,None,None);
    let warning = filename_latex_warning(&norm);
    Ok(ok_json(json!({
        "path": norm,
        "kind": req.kind,
        "warning": warning,
    })))
}

fn stage_files(state:&AppState,id:&str)->AppResult<TempDirGuard> {
    let root=state.cfg.workspaces_dir();
    let staging=TempDirGuard(root.join(format!("{id}.change.{}",uuid::Uuid::new_v4().simple())));
    copy_dir_recursive(&root.join(id),&staging.0)?;
    Ok(staging)
}

async fn delete_file_or_dir(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
    Query(q): Query<FilePathQuery>,
) -> AppResult<impl IntoResponse> {
    let user=resolve_access(&state, &headers, &id, true, false).await?.user;
    let _guard = state.collab.lock_workspace_edit(&id).await;
    let ws_dir = state.cfg.workspaces_dir().join(&id);
    let (norm, full) = resolve_under_root(&ws_dir, &q.path)?;
    if !full.exists() {
        return Err(AppError::NotFound(format!("文件或目录不存在: {norm}")));
    }
    let project=state.store.get_project(&id).await?.ok_or_else(||AppError::NotFound("项目不存在".into()))?;
    if project.main_file==norm || project.main_file.starts_with(&format!("{norm}/")) {
        return Err(AppError::Conflict("请先把另一份文稿设为主文件，再删除当前主稿。".into()));
    }
    let staging=stage_files(&state,&id)?;
    let target=staging.0.join(&norm);
    if full.is_dir() {std::fs::remove_dir_all(&target)?} else {std::fs::remove_file(&target)?}
    create_snapshot_locked(&state,&id,user.id,&user.display_name,format!("删除前 · {norm}"),"auto_compile").await?;
    let size=dir_size_bytes(&staging.0) as i64;
    install_staged_locked(&state,&id,&staging.0,size,Some((&[],std::slice::from_ref(&norm))),None).await?;
    state.collab.invalidate_prefix(&id,&norm);
    state.store.delete_yjs_states_by_prefix(&id,&norm).await?;
    Ok(ok_json(json!({ "deleted": norm })))
}

#[derive(Deserialize)]
struct RenameReq {
    old_path: String,
    new_path: String,
}

async fn rename_file_or_dir(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
    Json(req): Json<RenameReq>,
) -> AppResult<impl IntoResponse> {
    resolve_access(&state, &headers, &id, true, false).await?;
    let _guard = state.collab.lock_workspace_edit(&id).await;

    let ws_dir = state.cfg.workspaces_dir().join(&id);
    let (old_norm, old_full) = resolve_under_root(&ws_dir, &req.old_path)?;
    let (new_norm, new_full) = resolve_under_root(&ws_dir, &req.new_path)?;
    if !old_full.exists() {
        return Err(AppError::NotFound("原文件不存在".into()));
    }
    if new_full.exists() {
        return Err(AppError::Conflict("目标路径已存在".into()));
    }
    if old_full.is_dir() {
        if new_full.starts_with(&old_full) {
            return Err(AppError::BadRequest("不能将目录移入其自身".into()));
        }
        for entry in walkdir::WalkDir::new(&old_full).min_depth(1) {
            let entry = entry.map_err(|e| AppError::Internal(format!("读取待移动的目录失败: {e}")))?;
            let child = entry.path().strip_prefix(&old_full)
                .map_err(|e| AppError::Internal(e.to_string()))?;
            normalize_rel_path(&format!("{new_norm}/{}", child.to_string_lossy()))?;
        }
    }
    let project=state.store.get_project(&id).await?.ok_or_else(||AppError::NotFound("项目不存在".into()))?;
    let staging=stage_files(&state,&id)?;
    let dest=staging.0.join(&new_norm);
    if let Some(parent)=dest.parent(){std::fs::create_dir_all(parent)?}
    std::fs::rename(staging.0.join(&old_norm),&dest)?;
    let settings=if project.main_file==old_norm || project.main_file.starts_with(&format!("{old_norm}/")) {
        let entry=EntryPoint{compiler:project.compiler,main_file:format!("{new_norm}{}",&project.main_file[old_norm.len()..])};
        entry.validate(&staging.0)?;
        Some(entry)
    } else {None};
    let size=dir_size_bytes(&staging.0) as i64;
    install_staged_locked(&state,&id,&staging.0,size,Some((&[],&[])),settings).await?;
    state.collab.notify(&id,Some(&old_norm),Some(&new_norm));
    state.collab.invalidate_prefix(&id,&old_norm);
    state.store.delete_yjs_states_by_prefix(&id,&new_norm).await?;
    for old in state.store.writing_paths(&id).await?.into_values() {
        if old==old_norm || old.starts_with(&format!("{old_norm}/")) {
            if let Some(bytes)=state.store.load_yjs_state(&id,&old).await? {
                let new=format!("{new_norm}{}",&old[old_norm.len()..]);
                state.store.save_yjs_state(&id,&new,&bytes).await?;
            }
        }
    }
    state.store.delete_yjs_states_by_prefix(&id,&old_norm).await?;
    Ok(ok_json(json!({
        "old_path": old_norm,
        "new_path": new_norm,
        "warning": filename_latex_warning(&new_norm),
    })))
}

async fn serve_raw_file(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
    Query(q): Query<FilePathQuery>,
) -> AppResult<Response> {
    let access = resolve_access(&state, &headers, &id, false, false).await?;
    let _guard = state.collab.lock_project(&id).await;
    let ws_dir = state.cfg.workspaces_dir().join(&id);
    let base = if access.user.via_agent {
        Some(state.collab.refresh_source_hash_locked(&id).await?)
    } else {
        None
    };
    let (norm, full) = resolve_under_root(&ws_dir, &q.path)?;
    if !full.is_file() {
        return Err(AppError::NotFound("文件不存在".into()));
    }
    let bytes = std::fs::read(&full)?;
    if let Some(hash) = base {
        return Ok(([
            ("x-matchtex-base", hash.as_str()), ("content-type","application/octet-stream"),
            ("cache-control","no-store"), ("content-disposition","attachment"),
        ],bytes).into_response());
    }
    let safe_fname = urlencoding::encode(
        std::path::Path::new(&norm)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("file"),
    );

    // SECURITY: Only serve verified safe raster images or magic-byte-verified PDFs inline.
    // HTML, SVG, XML, JS, etc. MUST be forced as attachment + sandboxed CSP to block stored same-origin XSS!
    let force_download = q.download.unwrap_or(false);
    if !force_download && is_safe_inline_raster(&norm) {
        let mime = mime_guess::from_path(&norm)
            .first_or_octet_stream()
            .to_string();
        Ok((
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, mime),
                (header::X_CONTENT_TYPE_OPTIONS, "nosniff".to_string()),
                (header::CACHE_CONTROL, "no-store".to_string()),
            ],
            bytes,
        )
            .into_response())
    } else if !force_download
        && norm.to_ascii_lowercase().ends_with(".pdf")
        && bytes.starts_with(b"%PDF-")
    {
        Ok((
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, "application/pdf".to_string()),
                (header::X_CONTENT_TYPE_OPTIONS, "nosniff".to_string()),
                (header::X_FRAME_OPTIONS, "SAMEORIGIN".to_string()),
                (
                    header::CONTENT_DISPOSITION,
                    format!("inline; filename=\"document.pdf\"; filename*=UTF-8''{safe_fname}"),
                ),
                (header::CACHE_CONTROL, "no-store".to_string()),
            ],
            bytes,
        )
            .into_response())
    } else {
        Ok((
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, "application/octet-stream".to_string()),
                (header::X_CONTENT_TYPE_OPTIONS, "nosniff".to_string()),
                (
                    header::CONTENT_SECURITY_POLICY,
                    "sandbox; default-src 'none'".to_string(),
                ),
                (
                    header::CONTENT_DISPOSITION,
                    format!("attachment; filename=\"download\"; filename*=UTF-8''{safe_fname}"),
                ),
                (header::CACHE_CONTROL, "no-store".to_string()),
            ],
            bytes,
        )
            .into_response())
    }
}

async fn upload_files(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
    mut multipart: Multipart,
) -> AppResult<impl IntoResponse> {
    let user=resolve_access(&state, &headers, &id, true, false).await?.user;
    let ws_dir = state.cfg.workspaces_dir().join(&id);
    let max_project = state.cfg.compiler.max_project_mb * 1024 * 1024;
    let max_file = state.cfg.compiler.max_upload_mb * 1024 * 1024;

    let mut target_dir = String::new();
    let mut replace=None;
    let mut incoming=Vec::new();
    let mut uploaded = Vec::new();
    let mut warnings = Vec::new();

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| AppError::BadRequest(format!("读取上传数据失败: {e}")))?
    {
        let field_name = field.name().unwrap_or("").to_string();
        if field_name == "replace_base" {
            replace=Some(field.text().await.unwrap_or_default());
            continue;
        }
        if field_name == "dir" {
            target_dir = field.text().await.unwrap_or_default().trim().to_string();
            continue;
        }
        if field_name=="keep_existing" { continue; }
        let file_name = field
            .file_name()
            .map(|s| s.to_string())
            .unwrap_or_else(|| {
                let cst = chrono::FixedOffset::east_opt(8 * 3600).unwrap();
                format!(
                    "paste_{}.png",
                    Utc::now().with_timezone(&cst).format("%Y%m%d_%H%M%S")
                )
            });

        let bytes = field
            .bytes()
            .await
            .map_err(|e| AppError::BadRequest(format!("读取上传文件失败: {e}")))?;
        if bytes.len() as u64 > max_file {
            return Err(AppError::QuotaExceeded(format!(
                "单文件超过 {} MB 上限",
                state.cfg.compiler.max_upload_mb
            )));
        }

        incoming.push((file_name,bytes));
    }
    if incoming.is_empty() {return Err(AppError::BadRequest("请选择文件".into()))}
    let _guard=state.collab.lock_workspace_edit(&id).await;
    let mut unique=std::collections::HashSet::new();
    let mut changes=Vec::new();
    let mut overwritten=Vec::new();
    for (file,bytes) in incoming {
        let rel=if target_dir.is_empty(){file}else{format!("{}/{}",target_dir.trim_end_matches('/'),file)};
        let (norm,full)=resolve_under_root(&ws_dir,&rel)?;
        if !unique.insert(norm.to_lowercase()) || full.is_dir() {
            return Err(AppError::BadRequest(format!("文件名重复或与目录同名：{norm}")));
        }
        if let Some(w)=filename_latex_warning(&norm){warnings.push(json!({"path":norm,"warning":w}));}
        uploaded.push(norm.clone());
        if full.is_file() {
            if std::fs::read(&full)?==bytes.as_ref(){continue}
            overwritten.push(norm.clone());
        }
        changes.push((norm,bytes));
    }
    if !overwritten.is_empty() {
        let hash=state.collab.refresh_source_hash_locked(&id).await?;
        if replace.as_deref()!=Some(&hash) {
            return Ok((StatusCode::CONFLICT,Json(json!({"success":false,"code":"REPLACE_FILES","base":hash,
                "msg":format!("已存在「{}」{}。替换前会自动保留原稿。",overwritten[0],if overwritten.len()>1 {format!("等 {} 个同名文件",overwritten.len())}else{String::new()})}))).into_response());
        }
    }
    let mut size=dir_size_bytes(&ws_dir);
    if !changes.is_empty() {
        let staging=stage_files(&state,&id)?;
        for (name,bytes) in &changes {write_bytes_atomic(&staging.0.join(name),bytes)?;}
        size=dir_size_bytes(&staging.0);
        if size>max_project {return Err(AppError::QuotaExceeded(format!("项目空间超过 {} MB 配额上限",state.cfg.compiler.max_project_mb)))}
        if !overwritten.is_empty(){
            create_snapshot_locked(&state,&id,user.id,&user.display_name,format!("替换前 · {}",overwritten.join("、").chars().take(90).collect::<String>()),"auto_compile").await?;
        }
        install_staged_locked(&state,&id,&staging.0,size as i64,Some((&uploaded,&[])),None).await?;
    }
    Ok(ok_json(json!({
        "uploaded": uploaded,
        "warnings": warnings,
        "storage_bytes": size,
    })).into_response())
}

// ---- Compilation, PDF, SyncTeX, Wordcount ----

#[derive(Deserialize)]
struct CompileReq {
    #[serde(default)]
    clean: bool,
    compiler: Option<String>,
    main_file: Option<String>,
}

async fn trigger_compile(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
    Json(req): Json<CompileReq>,
) -> AppResult<impl IntoResponse> {
    let access = resolve_access(&state, &headers, &id, true, false).await?;
    let user = access.user;

    let main_file = req.main_file.as_deref().map(normalize_rel_path).transpose()?;

    let job = state
        .compiler
        .enqueue(id, user.id, req.compiler, main_file, req.clean, None)
        .await?;
    Ok(ok_json(job))
}

async fn cancel_compile(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
    Query(query): Query<PdfQuery>,
) -> AppResult<impl IntoResponse> {
    resolve_access(&state, &headers, &id, true, false).await?;
    let cancelled = state.compiler.cancel_if_current(&id, query.build_id.as_deref());
    Ok(ok_json(json!({ "cancelled": cancelled })))
}

async fn list_compile_jobs(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
) -> AppResult<impl IntoResponse> {
    resolve_access(&state, &headers, &id, false, false).await?;
    let jobs = state.store.list_compile_jobs(&id).await?;
    Ok(ok_json(jobs))
}

async fn get_compile_job(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath((id, job_id)): AxumPath<(String, String)>,
) -> AppResult<impl IntoResponse> {
    resolve_access(&state, &headers, &id, false, false).await?;
    let job = state
        .store
        .get_compile_job(&id, &job_id)
        .await?
        .ok_or_else(|| AppError::NotFound("编译记录不存在".into()))?;
    Ok(ok_json(job))
}

#[derive(Deserialize)]
struct PdfQuery {
    build_id: Option<String>,
    download: Option<bool>,
    filename: Option<String>,
}

/// Strictly verify that `build_id` belongs to `project.id` via DB and resolves strictly under `artifacts_dir/<project_id>`.
async fn resolve_verified_pdf_artifact(
    state: &AppState,
    project: &Project,
    requested_build_id: Option<String>,
) -> AppResult<std::path::PathBuf> {
    let build_id = requested_build_id
        .or_else(|| project.last_build_id.clone())
        .ok_or_else(|| AppError::NotFound("该项目尚未成功编译过 PDF".into()))?;
    validate_safe_id(&build_id)?;

    if !state.store.has_successful_build(&project.id, &build_id).await? {
        return Err(AppError::NotFound("当前项目没有此版 PDF".into()));
    }

    let proj_artifacts = state.cfg.artifacts_dir().join(&project.id);
    let (_, pdf_path) = resolve_under_root(&proj_artifacts, &format!("{build_id}.pdf"))?;
    if !pdf_path.is_file() {
        return Err(AppError::NotFound("PDF 产物已被清理，请重新编译".into()));
    }
    Ok(pdf_path)
}

#[derive(Deserialize)]
struct EditionQuery { verify:Option<bool> }

async fn build_source_state(
    Query(query): Query<EditionQuery>,
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath((id, job_id)): AxumPath<(String, String)>,
) -> AppResult<impl IntoResponse> {
    let access = resolve_access(&state, &headers, &id, false, false).await?;
    let pdf = resolve_verified_pdf_artifact(&state, &access.project, Some(job_id)).await?;
    let Some(info) = crate::compiler::input::read_info(&pdf)? else {
        return Ok(ok_json(json!({ "current": null, "backup": false, "last_build_id": access.project.last_build_id })));
    };
    let _guard = state.collab.lock_project(&id).await;
    let source_hash = if query.verify==Some(true) {
        crate::compiler::input::checked_pdf(&pdf)?;
        state.collab.refresh_source_hash_locked(&id).await?
    } else {state.collab.source_hash_locked(&id).await?};
    let project = state.store.get_project(&id).await?
        .ok_or_else(|| AppError::NotFound("项目不存在".into()))?;
    let current = info.pdf_hash.as_ref().map(|_| info.main_file == project.main_file
        && info.compiler == project.compiler && info.source_hash == source_hash);
    Ok(ok_json(json!({ "current": current, "backup": true,"inputs":info.inputs,"risks":info.risks,"missing_glyphs":info.diagnostics.missing_glyphs,"main_file":info.main_file,"reference_notes": info.reference_notes, "printed": info.printed, "last_build_id": project.last_build_id })))
}

async fn backup_build(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath((id, job_id)): AxumPath<(String, String)>,
) -> AppResult<impl IntoResponse> {
    let access = resolve_access(&state, &headers, &id, false, false).await?;
    let pdf = resolve_verified_pdf_artifact(&state, &access.project, Some(job_id.clone())).await?;
    let name = crate::paper_name::edition(&pdf, &access.project.title);
    let bytes = tokio::task::spawn_blocking(move || crate::compiler::input::backup(&pdf))
        .await.map_err(anyhow::Error::from)??;
    let archive = format!("{name}-含源文件.zip");
    let name = urlencoding::encode(&archive);
    Ok(([
        (header::CONTENT_TYPE, "application/zip".to_string()),
        (header::CONTENT_DISPOSITION, format!("attachment; filename=matchtex-{job_id}.zip; filename*=UTF-8''{name}")),
        (header::CACHE_CONTROL, "no-store".to_string()),
    ], bytes))
}

async fn serve_latest_pdf(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
    Query(q): Query<PdfQuery>,
) -> AppResult<Response> {
    let access = resolve_access(&state, &headers, &id, false, false).await?;
    let pdf_path = resolve_verified_pdf_artifact(&state, &access.project, q.build_id).await?;
    let bytes = crate::compiler::input::checked_pdf(&pdf_path)?;
    let dl_name = q
        .filename
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| format!("{}.pdf", crate::paper_name::edition(&pdf_path, &access.project.title)));
    let safe_name = urlencoding::encode(&dl_name);
    let disp = if q.download.unwrap_or(false) {
        format!("attachment; filename=\"output.pdf\"; filename*=UTF-8''{safe_name}")
    } else {
        format!("inline; filename=\"output.pdf\"; filename*=UTF-8''{safe_name}")
    };

    Ok((
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "application/pdf".to_string()),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff".to_string()),
            (header::CONTENT_DISPOSITION, disp),
            (header::CACHE_CONTROL, "no-store".to_string()),
        ],
        bytes,
    )
        .into_response())
}

#[derive(Deserialize)]
struct SyncTexForwardQuery {
    file: String,
    line: u32,
    #[serde(default)]
    column: u32,
    build_id: Option<String>,
}

// Hold the proof while SyncTeX reads its sidecar, even if a newer proof arrives.
async fn sync_target(state: &AppState, access: &ProjectAccess, build: Option<String>)
    -> AppResult<(std::path::PathBuf, Vec<std::path::PathBuf>, Option<std::sync::Arc<crate::snapshots::Proof>>)>
{
    let id = &access.project.id;
    if let Some(proof) = build.as_deref().and_then(|b| state.proofs.get(id, access.user.id, b).ok()) {
        return Ok((proof.pdf_path(), vec![proof.pdf_path().with_file_name("src")], Some(proof)));
    }
    let pdf = resolve_verified_pdf_artifact(state, &access.project, build).await?;
    let roots = vec![state.cfg.builds_dir().join(id).join("src"),
        pdf.with_extension("input").join("src"), state.cfg.workspaces_dir().join(id)];
    Ok((pdf, roots, None))
}

async fn synctex_forward(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
    Query(q): Query<SyncTexForwardQuery>,
) -> AppResult<impl IntoResponse> {
    let access = resolve_access(&state, &headers, &id, false, false).await?;
    let (pdf_path, roots, _proof) = sync_target(&state, &access, q.build_id).await?;
    let sources: Vec<_> = roots.iter().map(|root| root.as_path()).collect();
    let file_rel = normalize_rel_path(&q.file)?;
    let targets = forward_search(
        &state.cfg, &sources,
        &pdf_path,
        &file_rel,
        q.line,
        q.column,
    )
    .await?;
    Ok(ok_json(targets))
}

#[derive(Deserialize)]
struct SyncTexInverseQuery {
    page: u32,
    x: f64,
    y: f64,
    build_id: Option<String>,
}

async fn synctex_inverse(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
    Query(q): Query<SyncTexInverseQuery>,
) -> AppResult<impl IntoResponse> {
    let access = resolve_access(&state, &headers, &id, false, false).await?;
    let (pdf_path, roots, _proof) = sync_target(&state, &access, q.build_id).await?;
    let sources: Vec<_> = roots.iter().map(|root| root.as_path()).collect();
    let target = inverse_search(
        &state.cfg, &sources,
        &pdf_path,
        q.page,
        q.x,
        q.y,
    )
    .await?;
    Ok(ok_json(target))
}

async fn project_wordcount(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
) -> AppResult<impl IntoResponse> {
    let access = resolve_access(&state, &headers, &id, false, false).await?;
    // Never run texcount with its working directory in an editable workspace.
    let copy = crate::snapshots::TempDirGuard(state.cfg.builds_dir()
        .join(format!("count-{}", uuid::Uuid::new_v4().simple())));
    {
        let _guard = state.collab.lock_project(&id).await;
        crate::fs_utils::copy_dir_filtered(&state.cfg.workspaces_dir().join(&id), &copy.0,
            |path| is_text_file(&path.to_string_lossy()))?;
    }
    let res = count_project_words(&state.cfg, &copy.0, &access.project.main_file).await?;
    Ok(ok_json(res))
}

async fn project_presence(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
) -> AppResult<impl IntoResponse> {
    resolve_access(&state, &headers, &id, false, false).await?;
    let peers = state.collab.active_peers(&id).await;
    let list: Vec<_> = peers
        .into_iter()
        .map(|p| {
            json!({
                "conn_id": p.conn_id,
                "user_id": p.user_id,
                "display_name": p.display_name,
                "file_path": p.file_path,
            })
        })
        .collect();
    Ok(ok_json(list))
}

// ---- Snapshots ----

async fn list_snapshots(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
) -> AppResult<impl IntoResponse> {
    resolve_access(&state, &headers, &id, false, false).await?;
    let list = state.store.list_snapshots(&id).await?;
    Ok(ok_json(list))
}

#[derive(Deserialize)]
struct CreateSnapshotReq {
    #[serde(default)]
    label: String,
}

async fn create_snapshot(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
    Json(req): Json<CreateSnapshotReq>,
) -> AppResult<impl IntoResponse> {
    let access = resolve_access(&state, &headers, &id, true, false).await?;
    let user = access.user;
    let snap = create_project_snapshot(&state, &id, user.id, &user.display_name, req.label, "manual").await?;
    Ok(ok_json(snap))
}

async fn diff_snapshot(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath((id, snap_id)): AxumPath<(String, String)>,
) -> AppResult<impl IntoResponse> {
    resolve_access(&state, &headers, &id, false, false).await?;
    let diffs = diff_snapshot_vs_current(&state, &id, &snap_id).await?;
    Ok(ok_json(diffs))
}

async fn restore_snapshot(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath((id, snap_id)): AxumPath<(String, String)>,
) -> AppResult<impl IntoResponse> {
    let access = resolve_access(&state, &headers, &id, true, false).await?;
    let user = access.user;
    tokio::spawn(async move {
        restore_project_snapshot(&state, &id, &snap_id, user.id, &user.display_name).await
    }).await.map_err(anyhow::Error::from)??;
    Ok(ok_json(json!({ "restored": true })))
}

async fn delete_snapshot(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath((id, snap_id)): AxumPath<(String, String)>,
) -> AppResult<impl IntoResponse> {
    resolve_access(&state, &headers, &id, true, true).await?;
    delete_project_snapshot(&state, &id, &snap_id).await?;
    Ok(ok_json(json!({ "deleted": true })))
}

// ---- Admin Status ----

async fn admin_status(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> AppResult<impl IntoResponse> {
    let user = require_browser_auth(&headers, &state).await?;
    if !user.is_admin {
        return Err(AppError::Forbidden("仅管理员可查看系统状态".into()));
    }
    let (running, queued, max_concurrency) = state.compiler.stats();
    let (users_count, projects_count, jobs_count) = state.store.get_admin_stats().await?;
    let workspaces_bytes = dir_size_bytes(&state.cfg.workspaces_dir());
    let builds_bytes = dir_size_bytes(&state.cfg.builds_dir());
    let artifacts_bytes = dir_size_bytes(&state.cfg.artifacts_dir());
    let snapshots_bytes = dir_size_bytes(&state.cfg.snapshots_dir());

    Ok(ok_json(json!({
        "users_count": users_count,
        "projects_count": projects_count,
        "compile_jobs_count": jobs_count,
        "compiler": {
            "running": running,
            "queued": queued,
            "max_concurrency": max_concurrency,
            "timeout_secs": state.cfg.compiler.timeout_secs,
            "max_memory_mb": cfg!(windows).then_some(state.cfg.compiler.max_memory_mb),
        },
        "storage": {
            "workspaces_bytes": workspaces_bytes,
            "builds_bytes": builds_bytes,
            "artifacts_bytes": artifacts_bytes,
            "snapshots_bytes": snapshots_bytes,
            "total_bytes": workspaces_bytes + builds_bytes + artifacts_bytes + snapshots_bytes,
        }
    })))
}

// ---- WebSocket Yjs Collaboration ----

#[derive(Deserialize)]
struct WsCollabQuery {
    file: String,
    revision: Option<String>,
}

async fn ws_collab_handler(
    ws: WebSocketUpgrade,
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(project_id): AxumPath<String>,
    Query(q): Query<WsCollabQuery>,
) -> AppResult<Response> {
    let access = resolve_access(&state, &headers, &project_id, false, false).await?;
    let file_rel = normalize_rel_path(&q.file)?;
    let user_id = access.user.id;
    let display_name = access.user.display_name;
    let can_edit = access.role.can_edit();
    let collab = state.collab.clone();

    Ok(ws.on_upgrade(move |socket| {
        collab.handle_socket(
            socket,
            project_id,
            file_rel,
            q.revision,
            user_id,
            display_name,
            can_edit,
            #[cfg(feature = "server")]
            headers,
        )
    }))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::fs_utils::zip_directory_to_bytes;
    use crate::collab::CollabHub;
    use crate::compiler::queue::CompileQueue;
    use crate::config::AppConfig;
    use crate::store::MetadataStore;
    use axum::http::HeaderValue;
    use std::sync::Arc;

    pub(crate) async fn test_state(signed_in: bool) -> (AppState, std::path::PathBuf) {
        let mut cfg: AppConfig =
            toml::from_str(include_str!("../config/config.example.toml")).unwrap();
        let dir = std::env::temp_dir().join(format!("matchtex-acl-test-{}", uuid::Uuid::new_v4()));
        cfg.server.data_dir = dir.to_string_lossy().into_owned();
        cfg.test_anonymous = !signed_in;
        std::fs::create_dir_all(cfg.workspaces_dir()).unwrap();
        let cfg = Arc::new(cfg);
        let store = MetadataStore::connect(&cfg).await.unwrap();
        let collab = CollabHub::new(cfg.clone(), store.clone());
        let compiler = CompileQueue::new(cfg.clone(), store.clone(), collab.clone());
        let state = AppState {
            proofs: Default::default(),
            pairing: Default::default(),
            cfg,
            store,
            collab,
            compiler,
        };
        (state, dir)
    }

    pub(crate) fn make_project(id: &str, owner_id: u32) -> Project {
        let now = Utc::now();
        Project {
            id: id.to_string(),
            title: "Secret Thesis".into(),
            description: String::new(),
            owner_id,
            compiler: "xelatex".into(),
            main_file: "main.tex".into(),
            template_code: Some("blank".into()),
            storage_bytes: 0,
            last_build_id: None,
            is_archived: false,
            created_at: now,
            updated_at: now,
            role: Some(MemberRole::Owner),
            member_count: 1,
        }
    }

    #[tokio::test]
    async fn local_theme_persists_and_status_reports_only_enforced_limits() {
        use axum::{body::{to_bytes, Body}, http::Request};
        use tower::ServiceExt;

        let (state, dir) = test_state(true).await;
        let memory = state.cfg.compiler.max_memory_mb;
        let app = api_router().with_state(state);
        let send = |method: &str, path: &str, body: &'static str| {
            let req = Request::builder().method(method).uri(path)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body)).unwrap();
            let response = app.clone().oneshot(req);
            async move {
                let res = response.await.unwrap();
                assert_eq!(res.status(), StatusCode::OK);
                let bytes = to_bytes(res.into_body(), 65536).await.unwrap();
                serde_json::from_slice::<serde_json::Value>(&bytes).unwrap()["data"].take()
            }
        };
        assert_eq!(send("GET", "/me", "").await["theme_pref"], "light");
        send("PATCH", "/me", r#"{"theme_pref":"matchlight"}"#).await;
        assert_eq!(send("GET", "/me", "").await["theme_pref"], "matchlight");
        let status = send("GET", "/admin/status", "").await;
        assert_eq!(status["compiler"]["max_memory_mb"], json!(cfg!(windows).then_some(memory)));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn agent_connections_require_consent_and_keep_live_project_boundaries() {
        use axum::{body::{to_bytes, Body}, http::Request};
        use tower::ServiceExt;

        let (state, dir) = test_state(true).await;
        let owner = require_browser_auth(&HeaderMap::new(), &state).await.unwrap();
        let peer = AuthUser { id: owner.id + 1, ..owner.clone() };
        let own = make_project("p00000000001", owner.id);
        let shared = make_project("p00000000002", peer.id);
        state.store.create_project(&own, &owner).await.unwrap();
        state.store.create_project(&shared, &peer).await.unwrap();
        state.store.upsert_member(&shared.id, &owner, MemberRole::Viewer).await.unwrap();

        let app = api_router().with_state(state.clone());
        let request = |method: &str, path: &str, bearer: &str, body: String| {
            let mut req = Request::builder().method(method).uri(path)
                .header(header::CONTENT_TYPE, "application/json");
            if !bearer.is_empty() {
                req = req.header(header::AUTHORIZATION, bearer);
            }
            let call = app.clone().oneshot(req.body(Body::from(body)).unwrap());
            async move {
                let res = call.await.unwrap();
                let status = res.status().as_u16();
                let data = to_bytes(res.into_body(), 65536).await.unwrap();
                (status, String::from_utf8(data.to_vec()).unwrap())
            }
        };
        for path in ["/agent", "/agent?project=p00000000001"] {
            let (_, text) = request("GET", path, "", String::new()).await;
            assert!(text.contains(".auth") && !text.contains("/link"));
        }
        for single in [true, false] {
            let target = single.then_some(&shared.id);
            let scope = target.map(|id| format!("?project={id}")).unwrap_or_default();
            assert_eq!(request("POST", "/agent/link", "", String::new()).await.0, 400);
            let (_, raw) = request("POST", &format!("/agent/invitations{scope}"), "", String::new()).await;
            let ticket = serde_json::from_str::<serde_json::Value>(&raw).unwrap()["data"]["ticket"].as_str().unwrap().to_owned();
            let url = format!("/agent/link?invite={ticket}{}",scope.replace('?', "&"));
            let guide = request("GET", &url.replace("/link?", "?"), "", String::new()).await.1;
            assert_eq!(serde_json::from_str::<serde_json::Value>(&raw).unwrap()["data"]["start"], guide);
            assert!(guide.contains(&format!("/agent/link{scope}")) && guide.contains(&ticket));
            let (status, raw) = request("POST", &url, "", String::new()).await;
            assert_eq!(status, 200);
            assert_eq!(request("POST", &url, "", String::new()).await.0,400);
            let used = request("GET", &url.replace("/link?", "?"), "", String::new()).await.1;
            assert!(used.contains(".auth") && !used.contains("/link"));
            let bearer = raw.trim().strip_prefix("Authorization: ").unwrap();
            let get = |path| request("GET", path, bearer, String::new());
            assert_eq!(get("/projects").await.0, 401);
            let msg = get("/agent").await.1;
            let code = msg.split("连接码 ").nth(1).unwrap().chars().take(9).collect::<String>();
            let ready = request("GET", &format!("/agent/invitations/{ticket}"), "", String::new()).await.1;
            assert!(ready.contains(&code.replace('-', "")));
            let body = json!({"code":code.to_lowercase(), "name":"Lab", "project_id":target}).to_string();
            let approve = |data| request("POST", "/agent/connections", "", data);
            if single {
                assert_eq!(approve(json!({"code":code,"name":"wrong scope"}).to_string()).await.0, 400);
            }
            let (status, grant) = approve(body.clone()).await;
            assert_eq!(status, 200);
            assert!(!grant.contains("token_hash") && !grant.contains("mta_"));
            assert_eq!(approve(body).await.0, 400);
            assert_eq!(get("/agent/connections").await.0, 403);
            assert_eq!(get("/admin/status").await.0, 403);
            assert_eq!(request("POST", "/agent/invitations", bearer, String::new()).await.0, 403);
            let brief = get("/agent").await.1;
            let full = get("/agent?guide=full").await.1;
            assert!(brief.contains("?guide=full") && !brief.contains("synctex"));
            assert!(full.contains("synctex") && full.contains("review_url"));
            for id in [None, Some(&own.id), Some(&shared.id)] {
                let suffix = id.map(|p| format!("?project={p}")).unwrap_or_default();
                let (_, raw) = request("POST", &format!("/agent/invitations{suffix}"), "", String::new()).await;
                let invite = &serde_json::from_str::<serde_json::Value>(&raw).unwrap()["data"];
                let path = invite["url"].as_str().unwrap().split_once("/api").unwrap().1;
                let poll = format!("/agent/invitations/{}", invite["ticket"].as_str().unwrap());
                let can_reuse = if single { id == Some(&shared.id) } else { id != Some(&shared.id) };
                // Reading the public link alone never proves that an Agent has connected.
                assert_eq!(request("GET", path, "", String::new()).await.0, 200);
                assert!(request("GET", &poll, "", String::new()).await.1.contains(r#""reused":false"#));
                let (status, msg) = request("GET", path, bearer, String::new()).await;
                assert_eq!(status, if can_reuse { 200 } else { 403 });
                let ready = request("GET", &poll, "", String::new()).await.1;
                assert!(ready.contains(&format!(r#""reused":{can_reuse}"#)) && ready.contains(r#""code":null"#));
                if can_reuse {
                    if let Some(id) = id {
                        assert!(msg.contains(&format!("?guide=full&project={id}")));
                        let (_, guide) = request("GET", &format!("/agent?guide=full&project={id}"), bearer, String::new()).await;
                        assert!(guide.contains(id) && !guide.contains("GET /projects 列出项目"));
                    }
                    let redeem = path.replace("/agent?", "/agent/link?");
                    assert_eq!(request("POST", &redeem, "", String::new()).await.0, 400);
                }
            }
            let scope = if single { &shared.id } else { &own.id };
            for ep in ["compile/jobs", "snapshots"] {
                assert_eq!(request("GET", &format!("/projects/{scope}/{ep}"), bearer, String::new()).await.0, 200);
            }
            for ep in ["file", "snapshots"] {
                assert_eq!(request("POST", &format!("/projects/{scope}/{ep}"), bearer, "{}".into()).await.0, 403);
            }
            assert_eq!(get("/projects/p00000000001/tokens").await.0, 404);
            assert_eq!(request("DELETE", "/projects/p00000000001", bearer, String::new()).await.0, 403);
            let (status, list) = get("/projects").await;
            if single {
                assert_eq!(status, 403);
                assert_eq!(get("/projects/p00000000001").await.0, 403);
                assert_eq!(get("/projects/p00000000002").await.0, 200);
                assert_eq!(request("POST", "/projects/p00000000002/compile", bearer, "{}".into()).await.0, 403);
                state.store.remove_member(&shared.id, owner.id).await.unwrap();
                assert_eq!(get("/projects/p00000000002").await.0, 403);
                state.store.upsert_member(&shared.id, &owner, MemberRole::Editor).await.unwrap();
            } else {
                assert_eq!(status, 200);
                assert!(list.contains(&own.id) && !list.contains(&shared.id));
                assert_eq!(get("/projects/p00000000001").await.0, 200);
                assert_eq!(get("/projects/p00000000002").await.0, 403);
            }
            let grant: serde_json::Value = serde_json::from_str(&grant).unwrap();
            let id = grant["data"]["id"].as_str().unwrap();
            assert!(!state.store.revoke_agent(peer.id, id).await.unwrap());
            let reopened = MetadataStore::connect(&state.cfg).await.unwrap();
            assert_eq!(reopened.agent_connections(owner.id).await.unwrap().len(), 1);
            assert!(state.store.revoke_agent(owner.id, id).await.unwrap());
            assert_eq!(get("/agent").await.0, 401);
            assert_eq!(get("/projects/p00000000001").await.0, 401);
        }
        let _ = std::fs::remove_dir_all(dir);
    }


    #[tokio::test]
    async fn anonymous_access_is_always_blocked_even_with_legacy_share_token() {
        let (state, dir) = test_state(false).await;
        let owner = AuthUser {
            id: 1,
            email: "owner@example.com".into(),
            display_name: "Owner".into(),
            is_admin: false,
            via_agent: false,
            token_project_scope: None,
        };
        let proj = make_project("p1234567890a", owner.id);
        state.store.create_project(&proj, &owner).await.unwrap();
        let mut headers = HeaderMap::new();
        headers.insert("x-share-token", HeaderValue::from_static("legacy-token"));

        let err = resolve_access(&state, &headers, &proj.id, false, false)
            .await
            .err()
            .expect("anonymous user must be rejected");
        assert!(matches!(err, AppError::Unauthorized));

        // Non-existent project also returns Unauthorized (prevents project ID enumeration)
        let err2 = resolve_access(&state, &headers, "p00000000000", false, false)
            .await
            .err()
            .expect("anonymous probe must be rejected");
        assert!(matches!(err2, AppError::Unauthorized));

        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn member_only_acl_enforces_none_viewer_editor_owner_roles() {
        let (state, dir) = test_state(true).await;
        let owner = AuthUser {
            id: 1,
            email: "owner@example.com".into(),
            display_name: "Owner".into(),
            is_admin: false,
            via_agent: false,
            token_project_scope: None,
        };
        let viewer = AuthUser {
            id: 2,
            email: "viewer@example.com".into(),
            display_name: "Viewer".into(),
            is_admin: false,
            via_agent: false,
            token_project_scope: None,
        };
        let editor = AuthUser {
            id: 3,
            email: "editor@example.com".into(),
            display_name: "Editor".into(),
            is_admin: false,
            via_agent: false,
            token_project_scope: None,
        };

        let proj = make_project("pabcdef12345", owner.id);
        state.store.create_project(&proj, &owner).await.unwrap();
        state.store.upsert_member(&proj.id, &viewer, MemberRole::Viewer).await.unwrap();
        state.store.upsert_member(&proj.id, &editor, MemberRole::Editor).await.unwrap();

        let headers_for = |uid: u32, email: &str| {
            let mut h = HeaderMap::new();
            h.insert("x-dev-user-id", HeaderValue::from_str(&uid.to_string()).unwrap());
            h.insert("x-dev-user-email", HeaderValue::from_str(email).unwrap());
            h
        };

        // Outsider (logged-in user #99 not added by email) -> Forbidden for both read & write
        let outsider_h = headers_for(99, "outsider@example.com");
        assert!(matches!(
            resolve_access(&state, &outsider_h, &proj.id, false, false).await,
            Err(AppError::Forbidden(_))
        ));
        assert!(matches!(
            resolve_access(&state, &outsider_h, &proj.id, true, false).await,
            Err(AppError::Forbidden(_))
        ));

        // Viewer (added by email with viewer role) -> read OK, edit Forbidden, owner Forbidden
        let viewer_h = headers_for(2, "viewer@example.com");
        let v_access = resolve_access(&state, &viewer_h, &proj.id, false, false).await.unwrap();
        assert_eq!(v_access.role, MemberRole::Viewer);
        assert!(matches!(
            resolve_access(&state, &viewer_h, &proj.id, true, false).await,
            Err(AppError::Forbidden(_))
        ));
        assert!(matches!(
            resolve_access(&state, &viewer_h, &proj.id, true, true).await,
            Err(AppError::Forbidden(_))
        ));

        // Editor (added by email with editor role) -> read & edit OK, owner Forbidden
        let editor_h = headers_for(3, "editor@example.com");
        let e_access = resolve_access(&state, &editor_h, &proj.id, true, false).await.unwrap();
        assert_eq!(e_access.role, MemberRole::Editor);
        assert!(matches!(
            resolve_access(&state, &editor_h, &proj.id, true, true).await,
            Err(AppError::Forbidden(_))
        ));

        // Owner -> read, edit, owner all OK
        let owner_h = headers_for(1, "owner@example.com");
        let o_access = resolve_access(&state, &owner_h, &proj.id, true, true).await.unwrap();
        assert_eq!(o_access.role, MemberRole::Owner);

        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn failed_proof_is_disposable_and_cannot_publish() {
        use std::io::Read;

        let (state, dir) = test_state(true).await;
        let project = make_project("pproof123456", 1);
        let ws = state.cfg.workspaces_dir().join(&project.id);
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::write(ws.join("other.tex"), "original").unwrap();
        let candidate = dir.join("candidate");
        std::fs::create_dir_all(&candidate).unwrap();
        std::fs::write(candidate.join("other.tex"), "changed").unwrap();
        let patch = Some(Bytes::from(zip_directory_to_bytes(&candidate).unwrap()));
        let proof = crate::snapshots::proof_project_zip;
        let stale = proof(state.clone(), project.clone(), 1, patch.clone(), ProofOptions {base_hash:"stale".into(), ..Default::default()}, true).await;
        assert!(matches!(stale, Err(AppError::Conflict(_))));
        // Missing main.tex fails before invoking a local TeX installation.
        let data = proof(state.clone(), project.clone(), 1, patch, ProofOptions {base_hash:workspace_hash(&ws).unwrap(), ..Default::default()}, true).await.unwrap();
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(data)).unwrap();
        let mut report = String::new();
        zip.by_name("proof.json").unwrap().read_to_string(&mut report).unwrap();
        let report: serde_json::Value = serde_json::from_str(&report).unwrap();
        assert_eq!(report["job"]["status"], "failed");
        assert_eq!(state.proofs.status(&state, &project, 1).await.unwrap(),
            serde_json::json!({"running":false, "latest":null}));
        assert_eq!(report["preview"]["updated"][0], "other.tex");
        assert!(zip.by_name("proof.pdf").is_err());
        assert_eq!(std::fs::read_to_string(ws.join("other.tex")).unwrap(), "original");
        assert_eq!(std::fs::read_dir(state.cfg.workspaces_dir()).unwrap().count(), 1);
        assert!(state.store.list_compile_jobs(&project.id).await.unwrap().is_empty());
        assert!(state.store.list_snapshots(&project.id).await.unwrap().is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn imported_document_takes_precedence_over_a_fragment_named_main() {
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        std::fs::create_dir_all(&root).unwrap();
        let _cleanup = TempDirGuard(root.clone());
        std::fs::write(root.join("main.tex"), "% \\documentclass{article}\n\\section{Text}").unwrap();
        std::fs::write(root.join("paper.tex"), "% !TeX program = LuaLaTeX\n\\documentclass{book}\n\\begin{document}\n\\input{main}").unwrap();
        let files = vec!["main.tex".into(), "paper.tex".into()];
        assert_eq!(import_entry(&root, &files).unwrap(), ("paper.tex".into(), "lualatex".into()));
    }


    #[tokio::test]
    async fn obsolete_credentials_and_routes_grant_no_access() {
        use axum::body::Body;
        use tower::ServiceExt;
        let (state, dir) = test_state(true).await;
        let mut headers = HeaderMap::new();
        headers.insert("authorization", HeaderValue::from_static("Bearer mt_retired"));
        assert!(crate::auth::authenticate_optional(&headers, &state.cfg, &state.store).await.unwrap().is_none());
        for path in ["/projects/sample/tokens", "/projects/sample/shares", "/shares/x/info",
            "/projects/sample/sync-zip", "/projects/sample/sync-zip/preview",
            "/projects/sample/sync-zip/proof", "/projects/sample/compile/clean"] {
            let response = api_router().with_state(state.clone()).oneshot(
                axum::http::Request::builder().method("POST").uri(path).body(Body::empty()).unwrap()
            ).await.unwrap();
            assert_eq!(response.status(), StatusCode::NOT_FOUND, "{path}");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
