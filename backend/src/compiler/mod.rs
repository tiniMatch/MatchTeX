pub mod input;
pub mod log_parser;
pub mod queue;
pub mod sandbox;
pub mod synctex;

pub use queue::CompileQueue;

use std::path::Path;
use tokio::process::Command;

#[cfg(feature = "server")]
pub async fn verify_isolation(cfg: &crate::config::AppConfig) -> anyhow::Result<()> {
    let probe = tool(cfg, Path::new("/usr/bin/true"), &[], None)
        .output()
        .await?;
    anyhow::ensure!(
        probe.status.success(),
        "无法启用编译隔离，请检查 Docker 主机的 Linux Landlock 支持。{}",
        String::from_utf8_lossy(&probe.stderr).trim()
    );
    Ok(())
}

/// Desktop tools still run directly. In the server image setpriv applies the
/// filesystem and TCP restrictions to the entire subprocess tree, including
/// bibliography tools. Refuse to compile if the sandbox is not available.
fn tool(
    cfg: &crate::config::AppConfig,
    exe: &Path,
    inputs: &[&Path],
    out: Option<&Path>,
) -> Command {
    if !cfg.server.hosted() {
        return Command::new(exe);
    }
    let mut cmd = Command::new("/usr/bin/setpriv");
    cmd.env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", "/nonexistent")
        .env("LANG", "C.UTF-8")
        .args([
            "--no-new-privs",
            "--landlock-access",
            "fs",
            "--landlock-access",
            "net",
        ]);
    for rule in [
        "read-file,read-dir,execute:/usr",
        "read-file,read-dir:/etc",
        "read-file,read-dir:/var/lib/texmf",
        "read-file,read-dir:/var/cache/fontconfig",
        "read-file,read-dir:/opt/matchtex/config",
        "read-file,write-file:/dev/null",
        "read-file:/dev/urandom",
    ] {
        cmd.arg(format!("--landlock-rule=path-beneath:{rule}"));
    }
    for dir in inputs {
        cmd.arg(format!(
            "--landlock-rule=path-beneath:read-file,read-dir:{}",
            dir.display()
        ));
    }
    if let Some(dir) = out {
        cmd.env("HOME", dir).env("TMPDIR", dir)
            .arg(format!("--landlock-rule=path-beneath:read-file,read-dir,write-file,remove-file,make-reg,make-dir,remove-dir,truncate:{}", dir.display()));
    }
    cmd.arg("--").arg(exe);
    cmd
}
