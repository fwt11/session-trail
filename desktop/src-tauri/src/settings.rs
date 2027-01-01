//! 应用设置（阶段 2）：`<data_dir>/settings.json`，经 /api/settings GET/PUT 读写。
//! 主题/语言属纯展示偏好，存前端 localStorage；这里只放需要后端生效的项。
//! 白名单写入：未知键丢弃、数值钳制，防止手滑写坏扫描循环。

use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// 扫描安全网轮询间隔的合法范围（秒）
pub const SCAN_INTERVAL_MIN: u64 = 60;
pub const SCAN_INTERVAL_MAX: u64 = 3600;
pub const SCAN_INTERVAL_DEFAULT: u64 = 300;

pub fn settings_path(data_dir: Option<&Path>) -> PathBuf {
    let base = data_dir
        .map(|path| path.to_path_buf())
        .or_else(|| dirs::home_dir().map(|home| home.join(".session-trail")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("settings.json")
}

pub const MAX_TRUSTED_DIRS: usize = 200;
const MAX_TRUSTED_DIR_LEN: usize = 1000;

static SETTINGS_WRITE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// 绝对路径词法规范化：去 CurDir、折叠 ParentDir，保留根 `/`，去掉尾部分隔符。
fn clean_absolute(raw: &str) -> Option<PathBuf> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_TRUSTED_DIR_LEN {
        return None;
    }
    let path = Path::new(trimmed);
    if !path.is_absolute() {
        return None;
    }
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            std::path::Component::Prefix(prefix) => out.push(prefix.as_os_str()),
            std::path::Component::RootDir => out.push(std::path::MAIN_SEPARATOR.to_string()),
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                out.pop();
            }
            std::path::Component::Normal(seg) => out.push(seg),
        }
    }
    Some(out)
}

fn normalize_trusted_dirs(value: Option<&Value>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    if let Some(items) = value.and_then(Value::as_array) {
        for item in items {
            let Some(text) = item.as_str() else { continue };
            let Some(clean) = clean_absolute(text) else { continue };
            let s = clean.to_string_lossy().into_owned();
            if !out.contains(&s) {
                out.push(s);
                if out.len() >= MAX_TRUSTED_DIRS {
                    break;
                }
            }
        }
    }
    out
}

/// 读取设置；文件缺失/损坏时返回默认值（诚实降级，不报错打扰）
pub fn load(data_dir: Option<&Path>) -> Value {
    let default = json!({ "scan_interval_secs": SCAN_INTERVAL_DEFAULT, "trusted_dirs": [] });
    let Some(bytes) = std::fs::read(settings_path(data_dir)).ok() else {
        return default;
    };
    let Ok(Value::Object(mut map)) = serde_json::from_slice::<Value>(&bytes) else {
        return default;
    };
    let mut value = Value::Object(std::mem::take(&mut map));
    if value.get("scan_interval_secs").and_then(Value::as_u64).is_none() {
        value["scan_interval_secs"] = json!(SCAN_INTERVAL_DEFAULT);
    }
    let interval = value["scan_interval_secs"].as_u64().unwrap_or(SCAN_INTERVAL_DEFAULT);
    value["scan_interval_secs"] = json!(interval.clamp(SCAN_INTERVAL_MIN, SCAN_INTERVAL_MAX));
    value["trusted_dirs"] = json!(normalize_trusted_dirs(value.get("trusted_dirs")));
    value
}

/// 白名单保存：只接受已知键；调用方必须已持有 SETTINGS_WRITE_LOCK。
fn save_locked(data_dir: Option<&Path>, payload: &Value) -> Result<Value, String> {
    let mut current = load(data_dir);
    if let Some(v) = payload.get("scan_interval_secs").and_then(Value::as_u64) {
        current["scan_interval_secs"] = json!(v.clamp(SCAN_INTERVAL_MIN, SCAN_INTERVAL_MAX));
    }
    if let Some(raw) = payload.get("trusted_dirs") {
        if raw.is_array() {
            current["trusted_dirs"] = json!(normalize_trusted_dirs(Some(raw)));
        }
    }
    let path = settings_path(data_dir);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let pretty = serde_json::to_string_pretty(&current).map_err(|error| error.to_string())?;
    let tmp = path.with_file_name(format!("settings.json.tmp-{}", std::process::id()));
    std::fs::write(&tmp, pretty).map_err(|error| error.to_string())?;
    if let Err(error) = std::fs::rename(&tmp, &path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(error.to_string());
    }
    Ok(current)
}

pub fn save(data_dir: Option<&Path>, payload: &Value) -> Result<Value, String> {
    let _guard = SETTINGS_WRITE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    save_locked(data_dir, payload)
}

/// 在同一写锁内读最新 trusted_dirs 做并集落盘，避免并发确认互相覆盖。
pub fn add_trusted_dirs(data_dir: Option<&Path>, roots: &[String]) -> Result<Value, String> {
    let _guard = SETTINGS_WRITE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let current = load(data_dir);
    let mut merged: Vec<Value> = current
        .get("trusted_dirs")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    for root in roots {
        merged.push(Value::String(root.clone()));
    }
    save_locked(data_dir, &json!({ "trusted_dirs": merged }))
}

/// workdir 是否落在任一已信任根内（Path 组件前缀比较，root 不覆盖 root2）。
pub fn is_workdir_trusted(data_dir: Option<&Path>, workdir: &str) -> bool {
    let Some(target) = clean_absolute(workdir) else {
        return false;
    };
    let current = load(data_dir);
    normalize_trusted_dirs(current.get("trusted_dirs")).iter().any(|root| {
        Path::new(root).as_os_str() == "/" || target.starts_with(Path::new(root))
    })
}

/// 扫描间隔（秒）：设置值，缺省 300
pub fn scan_interval_secs(data_dir: Option<&Path>) -> u64 {
    load(data_dir)
        .get("scan_interval_secs")
        .and_then(Value::as_u64)
        .unwrap_or(SCAN_INTERVAL_DEFAULT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trusted_dirs_normalize_revoke_and_atomic_union() {
        let dir = tempfile::tempdir().unwrap();
        let data_dir = dir.path();
        let root = data_dir.join("root");
        let root2 = data_dir.join("root2");
        let sub = root.join("sub");
        let long = format!("/{}", "a".repeat(1200));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&sub).unwrap();
        assert_eq!(load(Some(data_dir))["trusted_dirs"], json!([]));
        assert!(!is_workdir_trusted(Some(data_dir), sub.to_str().unwrap()));

        save(Some(data_dir), &json!({
            "scan_interval_secs": 120,
            "trusted_dirs": [
                format!("{}/", root.to_string_lossy()),
                sub.to_str().unwrap(),
                root.to_string_lossy(),
                "relative/path",
                "",
                "   ",
                long,
                123,
            ]
        })).unwrap();
        let loaded = load(Some(data_dir));
        assert_eq!(loaded["scan_interval_secs"], json!(120));
        assert_eq!(loaded["trusted_dirs"], json!([root.to_string_lossy(), sub.to_string_lossy()]));
        assert!(is_workdir_trusted(Some(data_dir), sub.to_str().unwrap()));
        assert!(is_workdir_trusted(Some(data_dir), root.join("other").to_str().unwrap()));
        assert!(!is_workdir_trusted(Some(data_dir), root2.to_str().unwrap()));
        assert!(!is_workdir_trusted(Some(data_dir), "relative/path"));

        // 非数组忽略保持现值；空数组立即撤销无缓存
        save(Some(data_dir), &json!({"trusted_dirs": "all"})).unwrap();
        assert_eq!(load(Some(data_dir))["trusted_dirs"].as_array().unwrap().len(), 2);
        save(Some(data_dir), &json!({"trusted_dirs": []})).unwrap();
        assert!(!is_workdir_trusted(Some(data_dir), sub.to_str().unwrap()));
        assert_eq!(load(Some(data_dir))["scan_interval_secs"], json!(120));

        // 并发增量并集不丢更新
        let handles: Vec<_> = (0..8).map(|i| {
            let p = data_dir.to_path_buf();
            std::thread::spawn(move || {
                add_trusted_dirs(Some(&p), &[format!("/tmp/concurrent-trust-{i}")]).unwrap();
            })
        }).collect();
        for h in handles { h.join().unwrap(); }
        let after = load(Some(data_dir));
        assert_eq!(after["trusted_dirs"].as_array().unwrap().len(), 8, "{after}");
        let leftovers: Vec<_> = std::fs::read_dir(data_dir).unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|name| name.contains(".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "原子写不应残留临时文件: {leftovers:?}");
        assert_eq!(MAX_TRUSTED_DIRS, 200);
    }
}
