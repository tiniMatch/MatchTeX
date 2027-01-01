use crate::config::AppConfig;
use crate::error::{AppError, AppResult};
use crate::models::{AuthUser, MeResponse};
use crate::store::MetadataStore;
use axum::http::HeaderMap;
use chrono::{FixedOffset, Timelike, Utc};
use sha2::{Digest, Sha256};

pub fn sha256_hex(input: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(input.as_bytes());
    hex::encode(hasher.finalize())
}

/// Extract Bearer token from HTTP `Authorization: Bearer <token>` header.
pub fn extract_bearer_token(headers: &HeaderMap) -> Option<String> {
    let val = headers
        .get(axum::http::header::AUTHORIZATION)?
        .to_str()
        .ok()?
        .trim();
    let rest = val
        .strip_prefix("Bearer ")
        .or_else(|| val.strip_prefix("bearer "))?;
    let tok = rest.trim();
    if tok.is_empty() {
        None
    } else {
        Some(tok.to_string())
    }
}

/// A supplied credential must never fall back to the local user.
pub async fn authenticate_optional(
    headers: &HeaderMap,
    _cfg: &AppConfig,
    store: &MetadataStore,
) -> AppResult<Option<AuthUser>> {
    if let Some(bearer) = extract_bearer_token(headers) {
        let token_hash = sha256_hex(&bearer);
        if bearer.starts_with(crate::agent::PREFIX) {
            let Some(link) = store.agent_by_hash(&token_hash).await? else {
                return Ok(None);
            };
            let identity = store.token_identity(link.user_id, link.project_id).await?;
            #[cfg(feature = "server")]
            if _cfg.server.hosted() {
                let Some(user) = &identity else { return Ok(None) };
                if !crate::server::current(_cfg, &user.display_name, link.account_version.as_deref()) {
                    return Ok(None);
                }
            }
            return Ok(identity);
        }
        return Ok(None);
    }

    if headers.contains_key(axum::http::header::AUTHORIZATION) {
        return Ok(None);
    }
    #[cfg(feature = "server")]
    if _cfg.server.hosted() {
        return Ok(store.sessions.user(_cfg, headers));
    }
    #[cfg(test)]
    if _cfg.test_anonymous {
        return Ok(None);
    }
    let user = AuthUser {
        id: 1,
        email: "local@example.invalid".into(),
        display_name: "同学".into(),
        is_admin: true,
        via_agent: false,
        token_project_scope: None,
    };
    // Permission tests simulate other users without exposing a development login.
    #[cfg(test)]
    let user = if let Some(id) = headers
        .get("x-dev-user-id")
        .and_then(|v| v.to_str().ok()?.parse().ok())
    {
        AuthUser {
            id,
            email: headers
                .get("x-dev-user-email")
                .and_then(|v| v.to_str().ok())
                .unwrap_or_default()
                .into(),
            is_admin: false,
            ..user
        }
    } else {
        user
    };
    if store.get_user_profile(user.id).await?.is_none() {
        store.upsert_user_profile(&user).await?;
    }
    Ok(Some(user))
}

pub async fn require_auth(
    headers: &HeaderMap,
    cfg: &AppConfig,
    store: &MetadataStore,
) -> AppResult<AuthUser> {
    authenticate_optional(headers, cfg, store)
        .await?
        .ok_or(AppError::Unauthorized)
}

pub async fn build_me_response(
    user: &AuthUser,
    store: &MetadataStore,
) -> AppResult<MeResponse> {
    let profile = store.get_user_profile(user.id).await?;
    let theme_pref = profile.as_ref().map(|p| p.theme_pref.as_str()).unwrap_or("light");
    let name = if user.display_name.is_empty() { "同学" } else { &user.display_name };
    let hour = Utc::now().with_timezone(&FixedOffset::east_opt(8 * 3600).unwrap()).hour();
    let greeting = match hour {
        5..=11 => format!("上午好，{name}"),
        12..=13 => format!("午安，{name}"),
        14..=18 => format!("下午好，{name}"),
        19..=22 => format!("晚上好，{name}"),
        _ => format!("夜深了，注意休息，{name}"),
    };

    Ok(MeResponse {
        id: user.id,
        email: user.email.clone(),
        display_name: user.display_name.clone(),
        is_admin: user.is_admin,
        theme_pref: if theme_pref == "auto" { "light" } else { theme_pref }.into(),
        editor_prefs: profile.map(|p| p.editor_prefs).unwrap_or_default(),
        greeting,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sha256() {
        assert_eq!(
            sha256_hex("hello"),
            "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"
        );
    }
}
