use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use tauri::AppHandle;
use tauri_plugin_updater::{Update, UpdaterExt};
use tokio::sync::Mutex;

use crate::error::{AppError, AppResult};
use crate::models::{
    github_releases_page, UpdateCheckResult, UpdateInstallResult, UpdateProgressEvent, APP_VERSION,
};

/// 官方签名在线更新服务（基于 tauri-plugin-updater + Ed25519 公钥验签）
#[derive(Default)]
pub struct UpdaterService {
    pending: Mutex<Option<Update>>,
}

impl UpdaterService {
    pub fn new() -> Self {
        Self {
            pending: Mutex::new(None),
        }
    }

    /// 检查远端签名发布清单（latest.json）是否存在新版本
    pub async fn check_for_update(&self, app: &AppHandle) -> AppResult<UpdateCheckResult> {
        let updater = app
            .updater()
            .map_err(|e| AppError::Updater(format_updater_error(&e.to_string())))?;

        let maybe_update = updater
            .check()
            .await
            .map_err(|e| AppError::Updater(format_updater_error(&e.to_string())))?;

        let Some(update) = maybe_update else {
            *self.pending.lock().await = None;
            return Ok(UpdateCheckResult {
                current_version: APP_VERSION.to_string(),
                latest_version: Some(APP_VERSION.to_string()),
                has_update: false,
                release_url: github_releases_page(),
                release_notes: None,
                pub_date: None,
                can_auto_install: false,
                message: "当前已是最新版本".to_string(),
            });
        };

        let latest_version = update.version.clone();
        let current_version = update.current_version.clone();
        let release_notes = update
            .body
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let pub_date = update.date.map(|d| d.to_string());
        let release_url = format!(
            "{}/tag/v{}",
            github_releases_page(),
            latest_version.trim_start_matches('v')
        );

        *self.pending.lock().await = Some(update);

        Ok(UpdateCheckResult {
            current_version,
            latest_version: Some(latest_version.clone()),
            has_update: true,
            release_url,
            release_notes,
            pub_date,
            can_auto_install: true,
            message: format!("发现新版本 v{latest_version}（已启用签名校验）"),
        })
    }

    /// 下载、自动验证 Ed25519 签名并安装挂起的更新包
    pub async fn download_and_install<F>(
        &self,
        app: &AppHandle,
        on_progress: F,
    ) -> AppResult<UpdateInstallResult>
    where
        F: Fn(UpdateProgressEvent),
    {
        let update = match self.pending.lock().await.take() {
            Some(u) => u,
            None => {
                let updater = app
                    .updater()
                    .map_err(|e| AppError::Updater(format_updater_error(&e.to_string())))?;
                updater
                    .check()
                    .await
                    .map_err(|e| AppError::Updater(format_updater_error(&e.to_string())))?
                    .ok_or_else(|| AppError::Updater("当前已是最新版本，无需更新".to_string()))?
            }
        };

        let target_version = update.version.clone();
        on_progress(UpdateProgressEvent {
            stage: "downloading".to_string(),
            downloaded: 0,
            total: 0,
            percent: 0,
            message: format!("正在连接发布服务器下载 v{target_version}…"),
        });

        let downloaded = AtomicU64::new(0);
        let mut last_emit = Instant::now() - Duration::from_secs(1);

        let result = update
            .download_and_install(
                |chunk_len, content_len| {
                    let current = downloaded
                        .fetch_add(chunk_len as u64, Ordering::Relaxed)
                        .saturating_add(chunk_len as u64);
                    let total = content_len.unwrap_or(0);
                    let percent = calc_progress_percent(current, total);

                    if last_emit.elapsed() >= Duration::from_millis(80)
                        || (total > 0 && current >= total)
                    {
                        last_emit = Instant::now();
                        let message = if total > 0 {
                            format!("正在下载更新包… {percent}%")
                        } else {
                            "正在下载更新包…".to_string()
                        };
                        on_progress(UpdateProgressEvent {
                            stage: "downloading".to_string(),
                            downloaded: current,
                            total,
                            percent,
                            message,
                        });
                    }
                },
                || {
                    let final_bytes = downloaded.load(Ordering::Relaxed);
                    on_progress(UpdateProgressEvent {
                        stage: "installing".to_string(),
                        downloaded: final_bytes,
                        total: final_bytes,
                        percent: 100,
                        message: "签名验证通过，正在应用更新…".to_string(),
                    });
                },
            )
            .await;

        if let Err(err) = result {
            return Err(AppError::Updater(format_updater_error(&err.to_string())));
        }

        let final_bytes = downloaded.load(Ordering::Relaxed);
        on_progress(UpdateProgressEvent {
            stage: "ready".to_string(),
            downloaded: final_bytes,
            total: final_bytes,
            percent: 100,
            message: format!("v{target_version} 已安装就绪，重启后生效"),
        });

        Ok(UpdateInstallResult {
            version: target_version.clone(),
            installed: true,
            needs_restart: true,
            message: format!("新版本 v{target_version} 已完成签名校验与安装，请重启应用"),
        })
    }
}

/// 参考 cockpit-tools 最佳实践：macOS 下通过管道等待当前进程退出后经 LaunchServices 拉起新 .app，
/// 避免旧进程子树残留导致重启动作异常；Windows / Linux 直接调用 Tauri 官方 restart。
#[cfg(target_os = "macos")]
const MACOS_RELAUNCH_SCRIPT: &str = r#"
bundle="$1"
shift
while IFS= read -r _; do :; done
if [ "$#" -eq 0 ]; then
    exec /usr/bin/open -n -a "$bundle"
fi
exec /usr/bin/open -n -a "$bundle" --args "$@"
"#;

#[cfg(target_os = "macos")]
fn resolve_macos_app_bundle(executable: &std::path::Path) -> Option<&std::path::Path> {
    let macos_dir = executable.parent()?;
    let contents_dir = macos_dir.parent()?;
    let bundle_dir = contents_dir.parent()?;
    let valid = macos_dir.file_name()? == "MacOS"
        && contents_dir.file_name()? == "Contents"
        && bundle_dir.extension()? == "app";
    valid.then_some(bundle_dir)
}

/// 更新安装后优雅重启当前桌面应用
pub fn relaunch_after_update(app: &AppHandle) -> AppResult<()> {
    #[cfg(target_os = "macos")]
    {
        use std::process::{ChildStdin, Command, Stdio};
        use std::sync::Mutex as StdMutex;
        use tauri::Manager;

        static RELAUNCH_PIPE: StdMutex<Option<ChildStdin>> = StdMutex::new(None);
        let env = app.env();
        let exe = tauri::process::current_binary(&env)
            .map_err(|e| AppError::System(format!("定位当前应用路径失败：{e}")))?;

        if let Some(bundle) = resolve_macos_app_bundle(&exe) {
            let mut pipe = RELAUNCH_PIPE
                .lock()
                .map_err(|e| AppError::System(format!("重启锁异常：{e}")))?;
            if pipe.is_some() {
                return Ok(());
            }
            let mut child = Command::new("/bin/sh")
                .args(["-c", MACOS_RELAUNCH_SCRIPT, "netbox-update-relaunch"])
                .arg(bundle)
                .args(env.args_os.iter().skip(1))
                .env_remove("__CFBundleIdentifier")
                .env_remove("XPC_SERVICE_NAME")
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|e| AppError::System(format!("安排 macOS 更新重启失败：{e}")))?;
            *pipe = child.stdin.take();
            drop(pipe);
            app.exit(0);
            return Ok(());
        }
    }

    app.restart()
}

fn calc_progress_percent(downloaded: u64, total: u64) -> u8 {
    if total == 0 {
        return 0;
    }
    ((downloaded.saturating_mul(100)) / total).min(99) as u8
}

/// 将底层更新插件错误信息转换为清晰的中文提示
fn format_updater_error(raw: &str) -> String {
    let lower = raw.to_ascii_lowercase();
    if lower.contains("404")
        || lower.contains("not found")
        || lower.contains("valid release json")
        || lower.contains("release json")
    {
        return "远端暂未发布在线更新清单（latest.json），请确认仓库已配置签名密钥并发布带签名产物的 Release，或前往 GitHub 手动下载".to_string();
    }
    if lower.contains("signature") || lower.contains("minisign") || lower.contains("pubkey") {
        return format!("更新包签名校验未通过，已中止安装：{raw}");
    }
    if lower.contains("timed out") || lower.contains("timeout") {
        return "连接更新服务器超时，请检查网络或代理设置后重试".to_string();
    }
    if lower.contains("dns")
        || lower.contains("connect")
        || lower.contains("network")
        || lower.contains("error sending request")
    {
        return format!("无法连接更新服务器（支持系统 HTTP/SOCKS5 代理）：{raw}");
    }
    raw.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_progress_percent_clamping() {
        assert_eq!(calc_progress_percent(0, 0), 0);
        assert_eq!(calc_progress_percent(50, 100), 50);
        assert_eq!(calc_progress_percent(120, 100), 99);
    }

    #[test]
    fn test_format_updater_error_chinese_messages() {
        assert!(format_updater_error("HTTP 404 Not Found").contains("latest.json"));
        assert!(
            format_updater_error("Could not fetch a valid release JSON from the remote")
                .contains("latest.json")
        );
        assert!(format_updater_error("signature verification failed").contains("签名校验未通过"));
        assert!(format_updater_error("request timed out").contains("超时"));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn test_resolve_macos_app_bundle() {
        let exe = std::path::Path::new("/Applications/NetBox.app/Contents/MacOS/netbox");
        assert_eq!(
            resolve_macos_app_bundle(exe),
            Some(std::path::Path::new("/Applications/NetBox.app"))
        );
        let dev = std::path::Path::new("/Users/dev/target/debug/netbox");
        assert_eq!(resolve_macos_app_bundle(dev), None);
    }
}
