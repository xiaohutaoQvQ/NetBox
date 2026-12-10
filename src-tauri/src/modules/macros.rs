use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{OnceLock, RwLock};

use chrono::Local;
use uuid::Uuid;

pub use crate::models::CustomMacroVar;

static MACRO_COUNTER: AtomicU64 = AtomicU64::new(0);
static CUSTOM_MACROS: OnceLock<RwLock<Vec<CustomMacroVar>>> = OnceLock::new();

fn custom_store() -> &'static RwLock<Vec<CustomMacroVar>> {
    CUSTOM_MACROS.get_or_init(|| RwLock::new(Vec::new()))
}

/// 热更新当前生效的自定义宏变量表
pub fn set_custom_macros(vars: Vec<CustomMacroVar>) {
    if let Ok(mut guard) = custom_store().write() {
        *guard = vars;
    }
}

/// 读取当前自定义宏变量表
pub fn get_custom_macros() -> Vec<CustomMacroVar> {
    custom_store()
        .read()
        .map(|g| g.clone())
        .unwrap_or_default()
}

/// 展开文本中的自定义宏与内置动态宏：
/// 1. 优先替换用户自定义变量 `{{KEY}}`（支持在自定义值中嵌套引用内置动态宏）
/// 2. 再替换内置动态宏：
///    - `{{DATE}}`     当前本地日期 (YYYY-MM-DD)
///    - `{{TIME}}`     当前本地时间 (HH:MM:SS)
///    - `{{DATETIME}}` 当前日期时间 (YYYY-MM-DD HH:MM:SS)
///    - `{{UNIXTIME}}` Unix 秒级时间戳
///    - `{{UNIXMS}}`   Unix 毫秒级时间戳
///    - `{{COUNTER}}`  原子递增计数器（从 1 开始）
///    - `{{RANDOM}}`   随机 4 位数字 (0000-9999)
///    - `{{UUID}}`     随机 UUID v4
pub fn expand_macros(input: &str) -> String {
    if !input.contains("{{") {
        return input.to_string();
    }

    let mut out = input.to_string();

    // 第一阶段：替换用户自定义变量表
    if let Ok(vars) = custom_store().read() {
        for var in vars.iter() {
            let key = var.key.trim();
            if key.is_empty() {
                continue;
            }
            let placeholder = format!("{{{{{key}}}}}");
            if out.contains(&placeholder) {
                out = out.replace(&placeholder, &var.value);
            }
        }
    }

    if !out.contains("{{") {
        return out;
    }

    // 第二阶段：替换内置动态宏（同时自动展开自定义变量值中嵌套的内置宏）
    let now = Local::now();

    if out.contains("{{DATE}}") {
        out = out.replace("{{DATE}}", &now.format("%Y-%m-%d").to_string());
    }
    if out.contains("{{TIME}}") {
        out = out.replace("{{TIME}}", &now.format("%H:%M:%S").to_string());
    }
    if out.contains("{{DATETIME}}") {
        out = out.replace("{{DATETIME}}", &now.format("%Y-%m-%d %H:%M:%S").to_string());
    }
    if out.contains("{{UNIXTIME}}") {
        out = out.replace("{{UNIXTIME}}", &now.timestamp().to_string());
    }
    if out.contains("{{UNIXMS}}") {
        out = out.replace("{{UNIXMS}}", &now.timestamp_millis().to_string());
    }
    while let Some(pos) = out.find("{{COUNTER}}") {
        let next = MACRO_COUNTER.fetch_add(1, Ordering::Relaxed) + 1;
        out.replace_range(pos..pos + "{{COUNTER}}".len(), &next.to_string());
    }
    while let Some(pos) = out.find("{{RANDOM}}") {
        let bytes = Uuid::new_v4();
        let val = u16::from_le_bytes([bytes.as_bytes()[0], bytes.as_bytes()[1]]) % 10_000;
        out.replace_range(pos..pos + "{{RANDOM}}".len(), &format!("{val:04}"));
    }
    while let Some(pos) = out.find("{{UUID}}") {
        out.replace_range(pos..pos + "{{UUID}}".len(), &Uuid::new_v4().to_string());
    }
    out
}

/// 重置宏计数器
pub fn reset_macro_counter() {
    MACRO_COUNTER.store(0, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_expand_macros() {
        let res = expand_macros("SEQ={{COUNTER}},NEXT={{COUNTER}},R={{RANDOM}},U={{UUID}}");
        let parts: Vec<&str> = res.split(',').collect();
        let a: u64 = parts[0].strip_prefix("SEQ=").unwrap().parse().unwrap();
        let b: u64 = parts[1].strip_prefix("NEXT=").unwrap().parse().unwrap();
        assert!(a >= 1 && b > a);
        assert!(!res.contains("{{"));
        assert_eq!(expand_macros("plain text"), "plain text");
    }

    #[test]
    fn test_expand_custom_macros_with_nested_builtin() {
        set_custom_macros(vec![
            CustomMacroVar {
                id: "m1".into(),
                key: "DEVICE_ID".into(),
                value: "DEV-01".into(),
                description: "设备号".into(),
            },
            CustomMacroVar {
                id: "m2".into(),
                key: "TAG".into(),
                value: "PKT-{{COUNTER}}".into(),
                description: "带计数前缀".into(),
            },
        ]);
        let expanded = expand_macros("ID={{DEVICE_ID}};TAG={{TAG}}");
        assert!(expanded.starts_with("ID=DEV-01;TAG=PKT-"));
        assert!(!expanded.contains("{{"));
    }
}
