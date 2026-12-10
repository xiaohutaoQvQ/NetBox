use serde::Serialize;
use thiserror::Error;

/// NetBox 统一后端错误类型（序列化为清晰可读的中文字符串供前端展示）
#[derive(Error, Debug)]
pub enum AppError {
    #[error("本地数据异常：{0}")]
    Storage(String),

    #[error("通信传输异常：{0}")]
    Transport(String),

    #[error("在线更新异常：{0}")]
    Updater(String),

    #[error("系统操作失败：{0}")]
    System(String),

    #[error("参数无效：{0}")]
    InvalidInput(String),

    #[error("文件读写失败：{0}")]
    Io(#[from] std::io::Error),

    #[error("数据序列化失败：{0}")]
    Serde(#[from] serde_json::Error),

    #[error("应用框架异常：{0}")]
    Tauri(#[from] tauri::Error),
}

impl Serialize for AppError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(&self.to_string())
    }
}

impl From<String> for AppError {
    fn from(message: String) -> Self {
        Self::System(message)
    }
}

impl From<&str> for AppError {
    fn from(message: &str) -> Self {
        Self::System(message.to_string())
    }
}

/// 后端统一结果别名
pub type AppResult<T> = Result<T, AppError>;
