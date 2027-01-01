//! Self-hosted builds only. The operator provisions a high-entropy personal
//! login key out of band. Browsers only keep an expiring, revocable session.
use crate::{
    auth::sha256_hex,
    config::AppConfig,
    error::{ok_json, AppError, AppResult},
    models::{AuthUser, MemberRole},
    routes::resolve_access,
    state::AppState,
};
use axum::{
    extract::{DefaultBodyLimit, Path, State},
    http::{header, HeaderMap, Uri},
    response::IntoResponse,
    routing::{delete, get, post},
    Json, Router,
};
use dashmap::DashMap;
use serde::Deserialize;
use serde_json::json;
use std::{
    fs,
    io::Write,
    path::PathBuf,
    time::{Duration, Instant},
};
use tokio::sync::watch;

pub fn origin(value: &str) -> anyhow::Result<String> {
    let uri: Uri = value.parse()?;
    let host = uri.host().unwrap_or_default();
    anyhow::ensure!(
        !host.is_empty()
            && host
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-'))
            && !value.contains('@')
            && uri.path() == "/"
            && uri.query().is_none()
            && (uri.scheme_str() == Some("https")
                || (uri.scheme_str() == Some("http") && host == "127.0.0.1")),
        "MATCHTEX_ORIGIN 请填写站点 HTTPS 地址（本机试用可用 http://127.0.0.1:端口）"
    );
    Ok(format!(
        "{}://{}",
        uri.scheme_str().unwrap(),
        uri.authority().unwrap().as_str().to_ascii_lowercase()
    ))
}

fn key_path(cfg: &AppConfig, name: &str) -> Option<PathBuf> {
    if !(1..=32).contains(&name.len())
        || !name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
    {
        return None;
    }
    Some(cfg.data_path().join("accounts").join(name))
}

fn secret() -> String {
    hex::encode(rand::random::<[u8; 24]>())
}

pub fn account(cfg: &AppConfig) -> anyhow::Result<()> {
    let args: Vec<_> = std::env::args().skip(2).collect();
    let [action, name] = &args[..] else {
        anyhow::bail!("matchtex account add|reset|disable 用户名")
    };
    let path = key_path(cfg, name)
        .ok_or_else(|| anyhow::anyhow!("用户名限 1–32 位小写字母、数字、短横线或下划线"))?;
    fs::create_dir_all(cfg.data_path().join("accounts"))?;
    let key = format!("{name}.{}", secret());
    let hash = sha256_hex(&key);
    match action.as_str() {
        "add" => fs::File::create_new(path)?.write_all(hash.as_bytes())?,
        "reset" | "disable" if path.is_file() => {
            crate::fs_utils::write_bytes_atomic(
                &path,
                if action == "disable" {
                    b""
                } else {
                    hash.as_bytes()
                },
            )?;
            if action == "disable" {
                return Ok(());
            }
        }
        _ => anyhow::bail!("请检查用户名和操作。已有账号可 reset 或 disable"),
    }
    println!("{key}");
    Ok(())
}

fn version(cfg: &AppConfig, name: &str) -> Option<String> {
    fs::read_to_string(key_path(cfg, name)?)
        .ok()
        .filter(|v| v.len() == 64)
}

pub fn current(cfg: &AppConfig, name: &str, expected: Option<&str>) -> bool {
    expected.is_some() && version(cfg, name).as_deref() == expected
}

struct Login {
    user: AuthUser,
    version: String,
    expires: Instant,
}

#[derive(Default)]
pub struct Sessions {
    entries: DashMap<String, Login>,
    pub changed: watch::Sender<()>,
}

fn session_id(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(header::COOKIE)?
        .to_str()
        .ok()?
        .split(';')
        .find_map(|part| part.trim().strip_prefix("matchtex_session="))
}

impl Sessions {
    pub fn user(&self, cfg: &AppConfig, headers: &HeaderMap) -> Option<AuthUser> {
        let login = self.entries.get(session_id(headers)?)?;
        (login.expires > Instant::now()
            && current(cfg, &login.user.display_name, Some(&login.version)))
        .then(|| login.user.clone())
    }
}

pub fn session_version(state: &AppState, headers: &HeaderMap) -> AppResult<Option<String>> {
    if !state.cfg.server.hosted() {
        return Ok(None);
    }
    let id = session_id(headers).ok_or(AppError::Unauthorized)?;
    let session = state
        .store
        .sessions
        .entries
        .get(id)
        .ok_or(AppError::Unauthorized)?;
    Ok(Some(session.version.clone()))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/session", post(login).delete(logout))
        .route("/projects/:id/members", get(members).put(add))
        .route("/projects/:id/members/:uid", delete(remove))
        .layer(DefaultBodyLimit::max(2048))
        .route_layer(axum::middleware::from_fn(crate::agent::reject_device))
}

fn cookie(cfg: &AppConfig, id: &str, seconds: u64) -> String {
    let secure = if cfg.server.base_url.starts_with("https:") {
        "; Secure"
    } else {
        ""
    };
    format!("matchtex_session={id}; Path=/; HttpOnly; SameSite=Lax; Max-Age={seconds}{secure}")
}

#[derive(Deserialize)]
struct SignIn {
    key: String,
}

async fn login(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<SignIn>,
) -> AppResult<impl IntoResponse> {
    let key = req.key.trim();
    let (name, _) = key.split_once('.').ok_or(AppError::Unauthorized)?;
    let hash = sha256_hex(key);
    if !current(&state.cfg, name, Some(&hash)) {
        return Err(AppError::Unauthorized);
    }
    let user = state.store.account_user(name).await?;
    let sessions = &state.store.sessions;
    if let Some(old) = session_id(&headers) {
        sessions.entries.remove(old);
    }
    let id = secret();
    let lifetime = Duration::from_secs(7 * 24 * 3600);
    sessions.entries.retain(|_, v| v.expires > Instant::now());
    sessions.entries.insert(
        id.clone(),
        Login {
            user,
            version: hash,
            expires: Instant::now() + lifetime,
        },
    );
    sessions.changed.send_replace(());
    Ok((
        [(
            header::SET_COOKIE,
            cookie(&state.cfg, &id, lifetime.as_secs()),
        )],
        ok_json(()),
    ))
}

async fn logout(State(state): State<AppState>, headers: HeaderMap) -> impl IntoResponse {
    if let Some(id) = session_id(&headers) {
        state.store.sessions.entries.remove(id);
        state.store.sessions.changed.send_replace(());
    }
    (
        [(header::SET_COOKIE, cookie(&state.cfg, "", 0))],
        ok_json(()),
    )
}

async fn members(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> AppResult<impl IntoResponse> {
    resolve_access(&state, &headers, &id, false, true).await?;
    let list: Vec<_> = state
        .store
        .members(&id)
        .await
        .into_iter()
        .filter(|m| !m.role.is_owner())
        .map(|m| json!({"id":m.user_id,"name":m.display_name,"role":m.role}))
        .collect();
    Ok(ok_json(list))
}

#[derive(Deserialize)]
struct Invite {
    name: String,
    role: MemberRole,
}

async fn add(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(invite): Json<Invite>,
) -> AppResult<impl IntoResponse> {
    let _guard = state.collab.lock_project(&id).await;
    let owner = resolve_access(&state, &headers, &id, false, true).await?;
    let name = invite.name.trim();
    if invite.role.is_owner() || owner.user.display_name == name {
        return Err(AppError::BadRequest("不能更改创建者权限".into()));
    }
    if version(&state.cfg, name).is_none() {
        return Err(AppError::BadRequest(
            "找不到该账号，请核对本站用户名".into(),
        ));
    }
    let member = state.store.account_user(name).await?;
    state.store.upsert_member(&id, &member, invite.role).await?;
    state.store.sessions.changed.send_replace(());
    Ok(ok_json(()))
}

async fn remove(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path((id, uid)): Path<(String, u32)>,
) -> AppResult<impl IntoResponse> {
    let _guard = state.collab.lock_project(&id).await;
    let owner = resolve_access(&state, &headers, &id, false, true).await?;
    if owner.user.id == uid {
        return Err(AppError::BadRequest("不能移除创建者".into()));
    }
    state.store.remove_member(&id, uid).await?;
    state.store.sessions.changed.send_replace(());
    Ok(ok_json(()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::require_auth;

    #[test]
    fn hosted_origin_is_https_or_loopback_without_a_path() {
        assert_eq!(
            origin("https://Papers.example.org/").unwrap(),
            "https://papers.example.org"
        );
        assert_eq!(
            origin("http://127.0.0.1:8091").unwrap(),
            "http://127.0.0.1:8091"
        );
        for address in [
            "http://papers.example.org",
            "http://0.0.0.0:8090",
            "https://name@papers.example.org",
            "https://papers.example.org/p",
            "https://papers.example.org?key=x",
        ] {
            assert!(origin(address).is_err());
        }
    }

    #[tokio::test]
    async fn hosted_sessions_require_a_key_and_stop_working_after_rotation() {
        let (mut state, dir) = crate::routes::tests::test_state(true).await;
        let cfg = std::sync::Arc::make_mut(&mut state.cfg);
        cfg.server.host = "0.0.0.0".into();
        cfg.server.base_url = "https://papers.example.org".into();
        let mut headers = HeaderMap::new();
        assert!(require_auth(&headers, &state.cfg, &state.store)
            .await
            .is_err());
        assert!(key_path(&state.cfg, "../other").is_none());
        let path = key_path(&state.cfg, "author").unwrap();
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let key = format!("author.{}", secret());
        fs::write(&path, sha256_hex(&key)).unwrap();
        let res = login(State(state.clone()), headers.clone(), Json(SignIn { key }))
            .await
            .unwrap()
            .into_response();
        let cookie = res.headers()[header::SET_COOKIE].to_str().unwrap();
        assert!(
            cookie.contains("HttpOnly")
                && cookie.contains("Secure")
                && cookie.contains("SameSite=Lax")
        );
        headers.insert(
            header::COOKIE,
            cookie.split(';').next().unwrap().parse().unwrap(),
        );
        let user = require_auth(&headers, &state.cfg, &state.store)
            .await
            .unwrap();
        assert!(!user.is_admin);
        assert_eq!(user.display_name, "author");
        fs::write(&path, sha256_hex(&secret())).unwrap();
        assert!(require_auth(&headers, &state.cfg, &state.store)
            .await
            .is_err());
        fs::remove_dir_all(dir).unwrap();
    }
}
