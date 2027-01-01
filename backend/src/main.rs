mod agent;
mod auth;
mod collab;
mod compiler;
mod config;
mod error;
mod fs_utils;
mod models;
mod paper_name;
mod references;
mod recovery;
mod routes;
mod snapshots;
mod state;
mod store;
mod templates;

use crate::collab::CollabHub;
use crate::compiler::CompileQueue;
use crate::config::AppConfig;
use crate::state::AppState;
use crate::store::MetadataStore;
use axum::extract::{DefaultBodyLimit, Request, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::{Json, Router};
use serde_json::json;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use tower_http::services::{ServeDir, ServeFile};
use tower_http::trace::TraceLayer;
use tracing_subscriber::EnvFilter;

// TeX Live's runscript.dll uses the Windows ANSI code page. In particular,
// a Chinese folder name becomes "??" on an English system. Prefer the OS
// short name for existing directories, without moving any files.
#[cfg(windows)]
fn tex_directory(dir: PathBuf) -> PathBuf {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use windows_sys::Win32::Storage::FileSystem::GetShortPathNameW;
    if dir.as_os_str().as_encoded_bytes().is_ascii() {
        return dir;
    }
    let path: Vec<u16> = dir.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut short = vec![0u16; 32768];
    // SAFETY: path is NUL-terminated and short has the declared capacity.
    let len = unsafe { GetShortPathNameW(path.as_ptr(), short.as_mut_ptr(), short.len() as u32) } as usize;
    if len == 0 || len >= short.len() {
        return dir;
    }
    PathBuf::from(std::ffi::OsString::from_wide(&short[..len]))
}

// Only release bundles carry Resources/MatchTeX.toml. Do not depend on the
// caller's working directory, a system TeX install, or a writable app bundle.
fn packaged_config() -> anyhow::Result<Option<AppConfig>> {
    use anyhow::{Context, ensure};
    let exe = std::env::current_exe()?;
    let parent = exe.parent().context("找不到微光应用目录")?;
    let root = if cfg!(target_os = "macos") && parent.ends_with("MacOS") {
        parent.parent().unwrap().join("Resources")
    } else {
        parent.join("Resources")
    };
    let file = root.join("MatchTeX.toml");
    if !file.is_file() {
        return Ok(None);
    }
    let mut cfg: AppConfig = toml::from_str(&std::fs::read_to_string(file)?)?;
    // Public binary builds never accept a network binding from a bundle.
    cfg.server.host = "127.0.0.1".into();
    cfg.server.port = 8090;
    cfg.server.base_url = "http://127.0.0.1:8090".into();
    let (home, suffix, arch) = if cfg!(windows) {
        ("LOCALAPPDATA", "MatchTeX", "windows")
    } else {
        ("HOME", "Library/Application Support/MatchTeX", "universal-darwin")
    };
    let data = PathBuf::from(std::env::var_os(home).context("找不到个人数据目录")?).join(suffix);
    ensure!(data.is_absolute(), "个人数据目录必须为绝对路径");
    #[cfg(windows)]
    let root = tex_directory(root);
    let bin = root.join("tex/bin").join(arch);
    cfg.server.data_dir = data.to_string_lossy().into_owned();
    cfg.server.static_dir = root.join("web").to_string_lossy().into_owned();
    cfg.server.templates_dir = root.join("templates").to_string_lossy().into_owned();
    cfg.compiler.restricted_texmf_dir = root.join("config").to_string_lossy().into_owned();
    cfg.compiler.tex_bin_dir = bin.to_string_lossy().into_owned();
    for path in [root.join("web/index.html"), root.join("templates/manifest.json"),
                 root.join("config/texmf.cnf"), cfg.tex_executable("latexmk"), cfg.tex_executable("xelatex")] {
        ensure!(path.is_file(), "文件不完整，请完整解压后启动。缺少 {}", path.display());
    }
    Ok(Some(cfg))
}

fn open_desktop(url: &str) {
    if std::env::args_os().any(|a| a == "--no-browser") {
        return;
    }
    let mut open = if cfg!(windows) {
        let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_default());
        let mut cmd = std::process::Command::new(system.join("System32/rundll32.exe"));
        cmd.arg("url.dll,FileProtocolHandler");
        cmd
    } else {
        std::process::Command::new("/usr/bin/open")
    };
    println!("微光排印 MatchTeX   {url}");
    if open.arg(url).spawn().is_err() {
        eprintln!("请在浏览器中打开 {url}");
    }
    #[cfg(windows)]
    println!("请保持此窗口打开。结束写作请按 Ctrl+C。");
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("matchtex=info,tower_http=info")),
        )
        .init();

    let packaged = packaged_config()?;
    let desktop = packaged.is_some();
    let cfg = Arc::new(match packaged {
        Some(config) => config,
        None => AppConfig::load()?,
    });
    let addr: SocketAddr = format!("{}:{}", cfg.server.host, cfg.server.port).parse()?;
    let listener = tokio::net::TcpListener::bind(addr).await?;
    cfg.ensure_dirs()?;

    let store = MetadataStore::connect(&cfg).await?;
    if let Err(e) = store.mark_stale_jobs_failed().await {
        tracing::warn!(error = ?e, "failed to clean stale compile jobs on startup");
    }
    if let Err(e) = compiler::input::clean_interrupted(&cfg) {
        tracing::warn!(error = ?e, "failed to clean interrupted build inputs");
    }
    let collab = CollabHub::new(Arc::clone(&cfg), store.clone());
    let compiler = CompileQueue::new(Arc::clone(&cfg), store.clone(), Arc::clone(&collab));

    let state = AppState {
        proofs: Default::default(),
        pairing: Default::default(),
        cfg: Arc::clone(&cfg),
        store,
        collab,
        compiler,
    };

    snapshots::resume_swaps(&state).await?;
    let static_dir = PathBuf::from(&cfg.server.static_dir);
    let max_body = ((cfg.compiler.max_upload_mb + 2) * 1024 * 1024) as usize;

    let protected = Router::new()
        .nest("/api", routes::api_router())
        .merge(routes::ws_router())
        .layer(middleware::from_fn_with_state(
            state.clone(),
            enforce_same_origin,
        ));

    let app = web_routes(&static_dir)
        .merge(protected)
        .layer(DefaultBodyLimit::max(max_body))
        .layer(TraceLayer::new_for_http())
        .with_state(state);

    tracing::info!("MatchTeX (微光排印) listening on http://{addr}");
    tracing::info!("Data directory: {}", cfg.data_path().display());

    if desktop {
        open_desktop(&cfg.server.base_url);
    }
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    Ok(())
}

// Only actual navigation routes serve the SPA shell. An absent JS module,
// PDF or API endpoint must never be interpreted as a successful HTML response.
fn web_routes<S: Clone + Send + Sync + 'static>(dir: &std::path::Path) -> Router<S> {
    let shell = ServeFile::new(dir.join("index.html"));
    Router::new()
        .route_service("/", shell.clone())
        .route_service("/index.html", shell.clone())
        .route_service("/admin", shell.clone())
        .route_service("/p/:id", shell.clone())
        .route_service("/p/:id/review/:proof", shell)
        .layer(middleware::map_response(|mut response: Response| async move {
            response.headers_mut().insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));
            response
        }))
        .fallback_service(ServeDir::new(dir))
}

#[tokio::test]
async fn html_is_not_cached_and_missing_assets_never_receive_html() {
    use tower::ServiceExt;
    let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
    std::fs::create_dir_all(dir.join("assets")).unwrap();
    std::fs::write(dir.join("index.html"), "shell").unwrap();
    std::fs::write(dir.join("assets/main.js"), "script").unwrap();
    let router = web_routes(&dir);
    for path in ["/", "/index.html", "/p/p1234", "/p/p1234/review/b_1234", "/s/s1234", "/admin",
        "/assets/main.js", "/assets/gone.js", "/api/typo", "/examples/gone.pdf"] {
        let request = Request::builder().uri(path).body(axum::body::Body::empty()).unwrap();
        let response = router.clone().oneshot(request).await.unwrap();
        if path.starts_with("/s/") || path.contains("gone") || path.contains("typo") {
            assert_eq!(response.status(), StatusCode::NOT_FOUND, "{path}");
        } else if path.ends_with(".js") {
            assert!(response.headers()[header::CONTENT_TYPE].to_str().unwrap().contains("javascript"));
        } else {
            assert_eq!(response.status(), StatusCode::OK, "{path}");
            assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}

// Restrict the local HTTP and WebSocket API to this app, including read requests.
fn local_request(headers: &HeaderMap, base_url: &str) -> bool {
    let host = headers.get(header::HOST).and_then(|h| h.to_str().ok());
    if host != base_url.strip_prefix("http://") {
        return false;
    }
    if let Some(site) = headers.get("sec-fetch-site") {
        if site != "same-origin" && site != "none" {
            return false;
        }
    }
    let origin = if let Some(origin) = headers.get(header::ORIGIN) {
        origin.to_str().ok().map(str::to_owned)
    } else if let Some(referer) = headers.get(header::REFERER) {
        referer.to_str().ok().and_then(extract_origin_from_url)
    } else {
        // Non-browser clients such as a paired local Agent.
        return true;
    };
    origin.as_deref() == Some(base_url)
        || (cfg!(debug_assertions) && origin.as_deref() == Some("http://127.0.0.1:5175"))
}

async fn enforce_same_origin(
    State(state): State<AppState>,
    req: Request,
    next: Next,
) -> Response {
    if !local_request(req.headers(), &state.cfg.server.base_url) {
        return (StatusCode::FORBIDDEN, Json(json!({
            "success": false,
            "code": "ORIGIN_FORBIDDEN",
            "msg": "请从本机工作台访问",
        }))).into_response();
    }
    next.run(req).await
}

fn extract_origin_from_url(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    let host_port = rest.split('/').next()?;
    if host_port.is_empty() {
        return None;
    }
    Some(format!("{}://{}", scheme.to_lowercase(), host_port.to_lowercase()))
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        let _ = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("install SIGTERM handler")
            .recv()
            .await;
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
    tracing::info!("Shutdown signal received, stopping MatchTeX gracefully...");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_api_rejects_foreign_hosts_and_origins() {
        let mut h = HeaderMap::new();
        let base = "http://127.0.0.1:8090";
        h.insert(header::HOST, "example.org:8090".parse().unwrap());
        assert!(!local_request(&h, base));
        h.insert(header::HOST, "127.0.0.1:8090".parse().unwrap());
        assert!(local_request(&h, base));
        h.insert(header::ORIGIN, "http://127.0.0.1:9000".parse().unwrap());
        assert!(!local_request(&h, base));
        h.insert(header::ORIGIN, base.parse().unwrap());
        assert!(local_request(&h, base));
        h.insert("sec-fetch-site", "cross-site".parse().unwrap());
        assert!(!local_request(&h, base));
    }

    #[test]
    fn test_extract_origin_from_url() {
        assert_eq!(
            extract_origin_from_url("https://example.org/p/abc?x=1").as_deref(),
            Some("https://example.org")
        );
        assert_eq!(
            extract_origin_from_url("http://127.0.0.1:8090/api/projects").as_deref(),
            Some("http://127.0.0.1:8090")
        );
    }
}
