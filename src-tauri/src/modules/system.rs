use std::path::Path;
use std::process::Command;

use crate::error::{AppError, AppResult};
use crate::models::{github_repo_url, DataOverview};

/// 判断外部链接是否属于当前构建仓库的官方链接
fn is_allowed_external_url(url: &str) -> bool {
    let base = github_repo_url();
    url == base || url.starts_with(&format!("{base}/"))
}

/// 统计数据目录与主数据库文件大小（含 SQLite WAL/SHM 附属文件）
pub fn inspect_data_overview(db_path: &Path) -> DataOverview {
    let data_dir = db_path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| db_path.to_path_buf());
    let total_bytes = calc_dir_size(&data_dir);
    let mut db_bytes = file_len(db_path);
    if let Some(name) = db_path.file_name().and_then(|n| n.to_str()) {
        db_bytes += file_len(&data_dir.join(format!("{name}-wal")));
        db_bytes += file_len(&data_dir.join(format!("{name}-shm")));
    }

    DataOverview {
        data_dir: data_dir.to_string_lossy().into_owned(),
        db_path: db_path.to_string_lossy().into_owned(),
        total_bytes,
        db_bytes,
    }
}

/// 校验并在系统默认浏览器中打开外部链接
pub fn open_external_url(url: &str) -> AppResult<()> {
    if !is_allowed_external_url(url) {
        return Err(AppError::InvalidInput("仅允许打开官方仓库发布链接".to_string()));
    }
    open_target_in_os(url)
}

/// 跨平台使用系统默认程序打开本地目录或外部链接
pub fn open_target_in_os(target: &str) -> AppResult<()> {
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = Command::new("open");
        c.arg(target);
        c
    };

    #[cfg(target_os = "windows")]
    let mut cmd = {
        let mut c = Command::new("cmd");
        c.args(["/C", "start", "", target]);
        c
    };

    #[cfg(all(unix, not(target_os = "macos")))]
    let mut cmd = {
        let mut c = Command::new("xdg-open");
        c.arg(target);
        c
    };

    cmd.spawn()
        .map_err(|e| AppError::System(format!("无法打开系统目标：{e}")))?;
    Ok(())
}

fn file_len(path: &Path) -> u64 {
    std::fs::metadata(path).map(|m| m.len()).unwrap_or(0)
}

fn calc_dir_size(dir: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return file_len(dir);
    };
    let mut total = 0u64;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            total += calc_dir_size(&path);
        } else {
            total += file_len(&path);
        }
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_external_url_whitelist() {
        assert!(is_allowed_external_url(&format!("{}/releases", github_repo_url())));
        assert!(!is_allowed_external_url("https://github.com/other/repo/releases"));
        let err = open_external_url("https://evil.example.com/payload").unwrap_err();
        assert!(err.to_string().contains("仅允许打开官方仓库发布链接"));
    }
}
