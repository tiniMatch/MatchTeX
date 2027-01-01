use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct AppConfig {
    pub server: ServerConfig,
    #[cfg(test)]
    #[serde(skip)]
    pub test_anonymous: bool,
    pub compiler: CompilerConfig,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ServerConfig {
    #[serde(default = "default_host")]
    pub host: String,
    #[serde(default = "default_port")]
    pub port: u16,
    #[serde(default = "default_base_url")]
    pub base_url: String,
    #[serde(default = "default_static_dir")]
    pub static_dir: String,
    #[serde(default = "default_templates_dir")]
    pub templates_dir: String,
    #[serde(default = "default_data_dir")]
    pub data_dir: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CompilerConfig {
    #[serde(default = "default_concurrency")]
    pub max_concurrency: usize,
    #[serde(default = "default_timeout_secs")]
    pub timeout_secs: u64,
    #[serde(default = "default_max_memory_mb")]
    pub max_memory_mb: u64,
    #[serde(default = "default_max_project_mb")]
    pub max_project_mb: u64,
    #[serde(default = "default_max_upload_mb")]
    pub max_upload_mb: u64,
    #[serde(default = "default_keep_artifacts")]
    pub keep_artifacts: usize,
    #[serde(default = "default_restricted_texmf_dir")]
    pub restricted_texmf_dir: String,
    #[serde(default)]
    pub tex_bin_dir: String,
}

fn default_host() -> String {
    "127.0.0.1".into()
}
fn default_port() -> u16 {
    8090
}
fn default_base_url() -> String {
    "http://127.0.0.1:8090".into()
}
fn default_static_dir() -> String {
    "../frontend/dist".into()
}
fn default_templates_dir() -> String {
    "../templates".into()
}
fn default_data_dir() -> String {
    "../data".into()
}
fn default_concurrency() -> usize {
    1
}
fn default_timeout_secs() -> u64 {
    90
}
fn default_max_memory_mb() -> u64 {
    1200
}
fn default_max_project_mb() -> u64 {
    200
}
fn default_max_upload_mb() -> u64 {
    20
}
fn default_keep_artifacts() -> usize {
    3
}
fn default_restricted_texmf_dir() -> String {
    "./config".into()
}

impl ServerConfig {
    pub fn hosted(&self) -> bool {
        cfg!(feature = "server") && self.host == "0.0.0.0"
    }

    fn validate_local(&self) -> Result<()> {
        anyhow::ensure!(
            self.host == "127.0.0.1"
                && self.port != 0
                && self.base_url == format!("http://127.0.0.1:{}", self.port),
            "本地版只允许监听 127.0.0.1，base_url 必须与本地端口一致"
        );
        Ok(())
    }
}

impl AppConfig {
    pub fn load() -> Result<Self> {
        let cfg_path = std::env::var("MATCHTEX_CONFIG")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("config/config.toml"));
        let raw = std::fs::read_to_string(&cfg_path)
            .with_context(|| format!("读取配置文件失败: {}", cfg_path.display()))?;
        let mut cfg: AppConfig = toml::from_str(&raw)
            .with_context(|| format!("解析 TOML 配置文件失败: {}", cfg_path.display()))?;
        #[cfg(feature = "server")]
        if cfg.server.hosted() {
            cfg.server.base_url = crate::server::origin(&std::env::var("MATCHTEX_ORIGIN")?)?;
        }
        if !cfg.server.hosted() {
            cfg.server.validate_local()?;
        }
        if cfg.compiler.max_concurrency == 0 {
            cfg.compiler.max_concurrency = 1;
        }
        Ok(cfg)
    }

    pub fn data_path(&self) -> PathBuf {
        PathBuf::from(&self.server.data_dir)
    }

    pub fn workspaces_dir(&self) -> PathBuf {
        self.data_path().join("workspaces")
    }

    pub fn builds_dir(&self) -> PathBuf {
        self.data_path().join("builds")
    }

    pub fn artifacts_dir(&self) -> PathBuf {
        self.data_path().join("artifacts")
    }

    pub fn snapshots_dir(&self) -> PathBuf {
        self.data_path().join("snapshots")
    }

    pub fn templates_path(&self) -> PathBuf {
        PathBuf::from(&self.server.templates_dir)
    }

    pub fn restricted_texmf_path(&self) -> PathBuf {
        let p = PathBuf::from(&self.compiler.restricted_texmf_dir);
        if p.is_absolute() {
            p
        } else {
            std::env::current_dir()
                .unwrap_or_else(|_| PathBuf::from("."))
                .join(p)
        }
    }

    pub fn ensure_dirs(&self) -> Result<()> {
        for dir in [
            self.data_path(),
            self.workspaces_dir(),
            self.builds_dir(),
            self.artifacts_dir(),
            self.snapshots_dir(),
        ] {
            std::fs::create_dir_all(&dir)
                .with_context(|| format!("无法创建数据目录: {}", dir.display()))?;
        }
        // Ensure texmf.cnf exists inside restricted_texmf_dir (copy from texmf-restricted.cnf if needed)
        let texmf_dir = self.restricted_texmf_path();
        let restricted_src = texmf_dir.join("texmf-restricted.cnf");
        let target_cnf = texmf_dir.join("texmf.cnf");
        if restricted_src.exists() && !target_cnf.exists() {
            let _ = std::fs::copy(&restricted_src, &target_cnf);
        }
        Ok(())
    }

    pub fn tex_executable(&self, name: &str) -> PathBuf {
        let exe_name = if cfg!(windows) && !name.ends_with(".exe") {
            format!("{name}.exe")
        } else {
            name.to_string()
        };
        if self.compiler.tex_bin_dir.trim().is_empty() {
            PathBuf::from(exe_name)
        } else {
            Path::new(&self.compiler.tex_bin_dir).join(exe_name)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_config_rejects_public_bind_or_wrong_site() {
        let mut cfg: AppConfig =
            toml::from_str(include_str!("../config/config.example.toml")).unwrap();
        assert!(cfg.server.validate_local().is_ok());
        cfg.server.host = "0.0.0.0".into();
        assert!(cfg.server.validate_local().is_err());
        cfg.server.host = "127.0.0.1".into();
        cfg.server.base_url = "https://example.org".into();
        assert!(cfg.server.validate_local().is_err());
    }
}
