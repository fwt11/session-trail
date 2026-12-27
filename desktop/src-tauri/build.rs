//! 构建期校验前端资源目录（desktop/src-tauri/ui 已入版本库），再走 tauri-build。
//!
//! 前端源目录原在 Python 版 static/ 下，构建时由本脚本拷进 ui/。Python 版退场后
//! 前端源直接入版本库（ui/ 就是唯一事实源），构建期不再拷贝——只做存在性校验与
//! 内容哈希注入：rust-embed 读 ui/ 属宏展开期行为，cargo 不追踪其内容变化，
//! 前端改了但 ui/ 变化不触发主 crate 重编（0.2.8 踩坑）。这里把 ui/ 内容哈希注入
//! 环境变量：内容一变，主 crate 必然重编，嵌入的永远是最新前端。

use std::fs;
use std::path::{Path, PathBuf};

fn main() {
    ensure_ui_ready();
    tauri_build::build()
}

/// 前端资源目录（随仓库走，缺失说明检出不完整）
fn ui_dir() -> PathBuf {
    Path::new(&std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR")).join("ui")
}

fn ensure_ui_ready() {
    let ui = ui_dir();
    if !ui.is_dir() {
        panic!(
            "前端资源目录不存在: {}（ui/ 已入版本库，缺失说明检出不完整）",
            ui.display()
        );
    }
    let hash = ui_content_hash(&ui);
    println!("cargo:rustc-env=SESSION_TRAIL_UI_HASH={hash:x}");
    println!("cargo:rerun-if-changed={}", ui.display());
}

fn ui_content_hash(dir: &Path) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    fn walk(dir: &Path, hasher: &mut std::collections::hash_map::DefaultHasher) {
        let mut entries: Vec<PathBuf> = fs::read_dir(dir)
            .expect("read_dir ui")
            .map(|entry| entry.expect("dir entry").path())
            .collect();
        entries.sort(); // 稳定顺序
        for path in entries {
            if path.is_dir() {
                walk(&path, hasher);
            } else {
                path.hash(hasher);
                std::fs::read(&path).expect("read ui asset").hash(hasher);
            }
        }
    }
    walk(dir, &mut hasher);
    hasher.finish()
}
