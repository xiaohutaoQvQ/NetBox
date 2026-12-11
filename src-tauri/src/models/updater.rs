use serde::Serialize;

/// 编译期注入的 GitHub 仓库（格式：owner/repo）；未注入时回落默认仓库
pub const GITHUB_REPO: &str = match option_env!("NETBOX_GITHUB_REPO") {
    Some(repo) if !repo.is_empty() => repo,
    _ => "xiaohutaoQvQ/NetBox",
};

/// 当前构建渠道对应的 GitHub 仓库根地址（供外链白名单校验）
pub fn github_repo_url() -> String {
    format!("https://github.com/{GITHUB_REPO}")
}

/// 当前构建渠道对应的 GitHub Releases 页面地址
pub fn github_releases_page() -> String {
    format!("https://github.com/{GITHUB_REPO}/releases")
}

/// 数据目录与占用大小信息
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DataOverview {
    pub data_dir: String,
    pub db_path: String,
    pub total_bytes: u64,
    pub db_bytes: u64,
}

/// 版本更新检查结果（基于 Tauri 官方签名更新清单）
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheckResult {
    pub current_version: String,
    pub latest_version: Option<String>,
    pub has_update: bool,
    pub release_url: String,
    pub release_notes: Option<String>,
    pub pub_date: Option<String>,
    pub can_auto_install: bool,
    pub message: String,
}

/// 在线更新下载与签名校验安装实时进度事件
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProgressEvent {
    /// 阶段：downloading / verifying / installing / ready
    pub stage: String,
    pub downloaded: u64,
    pub total: u64,
    pub percent: u8,
    pub message: String,
}

/// 在线更新安装结果
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInstallResult {
    pub version: String,
    pub installed: bool,
    pub needs_restart: bool,
    pub message: String,
}
