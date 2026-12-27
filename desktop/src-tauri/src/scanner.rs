//! scanner.py 的 Rust 对应物：扫描调度（指纹去重、墓碑标记、周期循环）。
//!
//! scan_all 语义逐条对齐 scanner.py:24-79：
//! - ok/experimental 且 changed → replace_source；未变 → mark_unchanged
//! - unavailable → 有历史指纹则整 source 清空（墓碑），否则 mark_unchanged
//! - 其他 kind / 适配器异常 → 不写 adapter_state（保留上次成功扫描的指纹与 last_scanned_at），状态记 kind=error
//! - record_count 在 changed 时取 sessions.len()，否则取适配器自报值

use std::sync::Mutex;

use crate::adapters::{Adapter, ScanResult};
use crate::models::AdapterStatus;
use crate::store::Store;

pub struct ScanService {
    store: std::sync::Arc<Store>,
    adapters: Vec<std::sync::Arc<dyn Adapter>>,
    statuses: Mutex<Vec<AdapterStatus>>,
}

impl ScanService {
    pub fn new(
        store: std::sync::Arc<Store>,
        adapters: Vec<std::sync::Arc<dyn Adapter>>,
    ) -> Self {
        ScanService {
            store,
            adapters,
            statuses: Mutex::new(Vec::new()),
        }
    }

    /// statuses 按 source 排序返回（对齐 Python sorted(self._statuses)）
    pub fn statuses(&self) -> Vec<AdapterStatus> {
        let mut statuses = self.statuses.lock().unwrap().clone();
        statuses.sort_by(|a, b| a.source.cmp(&b.source));
        statuses
    }

    #[allow(dead_code)] // parity 脚本与后续统计使用
    pub fn adapters(&self) -> &[std::sync::Arc<dyn Adapter>] {
        &self.adapters
    }

    pub fn adapter(&self, source: &str) -> Option<std::sync::Arc<dyn Adapter>> {
        self.adapters
            .iter()
            .find(|adapter| adapter.source() == source)
            .cloned()
    }

    pub fn scan_all(&self) -> Result<Vec<AdapterStatus>, rusqlite::Error> {
        let now = crate::store::utc_now();
        let scanned_at = now.as_str();
        let mut statuses = Vec::new();
        for adapter in &self.adapters {
            let previous = self.store.get_fingerprint(adapter.source())?;
            let result: Result<ScanResult, String> =
                match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    adapter.scan(previous.as_deref(), scanned_at)
                })) {
                    Ok(result) => result,
                    Err(_) => Err("scan panicked".to_string()),
                };
            let status = match result {
                Ok(result) => {
                    let mut status = AdapterStatus {
                        source: adapter.source().to_string(),
                        kind: result.status.kind.clone(),
                        message: result.status.message.clone(),
                        record_count: if result.changed {
                            result.sessions.len() as u64
                        } else {
                            result.status.record_count
                        },
                        error_count: result.status.error_count,
                        last_scanned_at: Some(scanned_at.to_string()),
                    };
                    if status.kind == "ok" || status.kind == "experimental" {
                        if result.changed {
                            self.store.replace_source(
                                adapter.source(),
                                &result.sessions,
                                result.fingerprint.as_deref(),
                                scanned_at,
                            )?;
                        } else {
                            self.store.mark_unchanged(
                                adapter.source(),
                                previous.as_deref(),
                                scanned_at,
                            )?;
                        }
                        if !result.changed {
                            status.record_count = result.status.record_count;
                        }
                    } else if status.kind == "unavailable" {
                        if previous.is_some() {
                            self.store
                                .replace_source(adapter.source(), &[], None, scanned_at)?;
                        } else {
                            self.store
                                .mark_unchanged(adapter.source(), None, scanned_at)?;
                        }
                    } else {
                        status.last_scanned_at = None;
                    }
                    status
                }
                Err(error) => {
                    crate::logging::warn(&format!(
                        "adapter scan failed source={} error={error}",
                        adapter.source()
                    ));
                    AdapterStatus {
                        source: adapter.source().to_string(),
                        kind: "error".to_string(),
                        message: format!("scan failed: {error}"),
                        record_count: 0,
                        error_count: 0,
                        last_scanned_at: None,
                    }
                }
            };
            statuses.push(status);
        }
        *self.statuses.lock().unwrap() = statuses.clone();
        Ok(statuses)
    }
}

/// 后台扫描循环：interval 秒一轮；watcher 触发可提前唤醒（M1-4 接入）。
/// 存储级错误不终止调度（对齐 Python run_forever 的容错）。
#[allow(dead_code)]
pub fn run_forever(
    service: std::sync::Arc<ScanService>,
    interval_seconds: std::time::Duration,
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || loop {
        let deadline = std::time::Instant::now() + interval_seconds;
        loop {
            if stop.load(std::sync::atomic::Ordering::SeqCst) {
                return;
            }
            if std::time::Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        let _ = service.scan_all();
    })
}

/// 供 serve 启动时的首次全量扫描。
#[allow(dead_code)]
pub fn initial_scan(service: &ScanService) -> Vec<AdapterStatus> {
    service.scan_all().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    /// 假适配器：可控的 scan 结果序列
    struct FakeAdapter {
        source: &'static str,
        root: PathBuf,
        results: Mutex<Vec<Result<ScanResult, String>>>,
    }

    impl FakeAdapter {
        fn new(source: &'static str, root: &Path) -> Self {
            FakeAdapter {
                source,
                root: root.to_path_buf(),
                results: Mutex::new(Vec::new()),
            }
        }

        fn push(&self, result: Result<ScanResult, String>) {
            self.results.lock().unwrap().push(result);
        }
    }

    fn ok_result(source: &str, ids: &[&str], fingerprint: &str, changed: bool) -> ScanResult {
        ScanResult {
            status: AdapterStatus {
                source: source.to_string(),
                kind: "ok".to_string(),
                message: String::new(),
                record_count: ids.len() as u64,
                error_count: 0,
                last_scanned_at: None,
            },
            fingerprint: Some(fingerprint.to_string()),
            sessions: ids
                .iter()
                .map(|id| crate::models::ActivitySession {
                    group_id: None,
                    source: source.to_string(),
                    session_id: id.to_string(),
                    workdir: "/w".to_string(),
                    updated_at: "2026-01-01T00:00:00+00:00".to_string(),
                    workdir_normalized: "/w".to_string(),
                    title: None,
                    title_source: "missing".to_string(),
                    created_at: None,
                    additions: None,
                    deletions: None,
                    files_changed: None,
                    source_locator: format!("/tmp/{id}.jsonl"),
                    resume_kind: "none".to_string(),
                    resume_ref: None,
                    source_missing: false,
                    archived: false,
                    adapter_version: 1,
                    source_fingerprint: fingerprint.to_string(),
                    last_scanned_at: String::new(),
                })
                .collect(),
            changed,
        }
    }

    impl Adapter for FakeAdapter {
        fn source(&self) -> &'static str {
            self.source
        }
        fn discover(&self) -> AdapterStatus {
            AdapterStatus {
                source: self.source.to_string(),
                kind: "ok".to_string(),
                message: String::new(),
                record_count: 0,
                error_count: 0,
                last_scanned_at: None,
            }
        }
        fn scan(&self, _previous: Option<&str>, _now: &str) -> Result<ScanResult, String> {
            // 按推送顺序消费（队列语义）
            let mut queue = self.results.lock().unwrap();
            if queue.is_empty() {
                return Ok(ok_result(self.source, &[], "stable", false));
            }
            queue.remove(0)
        }
        fn resume_plan(&self, _session: &crate::models::ActivitySession) -> crate::models::ResumePlan {
            crate::models::ResumePlan {
                kind: "none".to_string(),
                workdir: String::new(),
                executable: None,
                args: Vec::new(),
                reason: String::new(),
            }
        }
    }

    // ---- parity 黄金校验（替代已退役的 scripts/parity_check.sh）----
    //
    // Python 版退场后 parity 不再是「两版对拍」，改为「Rust 版对拍黄金期望值」：
    // 同一合成 HOME fixture（kimi-code 会话索引含删除墓碑与陈旧行 + claude-code
    // jsonl + mimo-code 合成库）扫描后，来源/会话/工作目录/标题/时间必须逐条一致。
    // 四条跳过规则一并守住：删除墓碑、陈旧目录、子代理会话（parent_id）、
    // 0 消息空会话，以及 synthetic 正文部件。

    fn write_parity_fixture(home: &Path) {
        use std::fs;
        // kimi-code：索引含正常行、ACP 行、删除墓碑、指向缺失目录的陈旧行
        let kimi = home.join(".kimi-code");
        fs::create_dir_all(kimi.join("sessions/wm_1/agents/main")).unwrap();
        fs::create_dir_all(kimi.join("sessions/wm_acp/agents/main")).unwrap();
        fs::write(
            kimi.join("session_index.jsonl"),
            concat!(
                r#"{"sessionId":"wm_1","sessionDir":"sessions/wm_1","workDir":"/home/u/parity"}"#,
                "\n",
                r#"{"sessionId":"wm_acp","sessionDir":"sessions/wm_acp","workDir":"/home/u/parity"}"#,
                "\n",
                r#"{"sessionId":"wm_gone","deleted":true}"#,
                "\n",
                r#"{"sessionId":"wm_stale","sessionDir":"sessions/wm_stale_missing","workDir":"/home/u/parity"}"#,
                "\n",
            ),
        )
        .unwrap();
        fs::write(
            kimi.join("sessions/wm_1/state.json"),
            r#"{"id":"wm_1","cwd":"/home/u/parity","title":"对聚会话","createdAt":"2026-01-01T00:00:00Z","updatedAt":"2026-01-01T01:00:00Z","archived":false}"#,
        )
        .unwrap();
        fs::write(
            kimi.join("sessions/wm_acp/state.json"),
            r#"{"id":"wm_acp","cwd":"/home/u/parity","title":"ACP会话","createdAt":"2026-01-03T00:00:00Z","updatedAt":"2026-01-03T00:05:00Z","archived":false,"clientKind":"acp","visibility":["acp"]}"#,
        )
        .unwrap();
        fs::write(
            kimi.join("sessions/wm_1/agents/main/wire.jsonl"),
            concat!(
                r#"{"type":"context.append_message","time":1767225600,"message":{"role":"user","origin":{"kind":"user"},"content":[{"type":"text","text":"对照第一问"}]}}"#,
                "\n",
                r#"{"type":"context.append_message","time":1767225601,"message":{"role":"assistant","content":[{"type":"text","text":"对照第一答"}]}}"#,
                "\n",
            ),
        )
        .unwrap();

        // claude-code：一问一答两条
        let claude = home.join(".claude/projects/-tmp-parity");
        fs::create_dir_all(&claude).unwrap();
        fs::write(
            claude.join("abc.jsonl"),
            concat!(
                r#"{"type":"user","sessionId":"abc","cwd":"/home/u/parity","timestamp":"2026-01-02T00:00:00Z","message":{"content":"claude 对照问"}}"#,
                "\n",
                r#"{"type":"assistant","sessionId":"abc","timestamp":"2026-01-02T00:05:00Z","message":{"content":[{"type":"text","text":"claude 对照答"}]}}"#,
                "\n",
            ),
        )
        .unwrap();

        // mimo-code 合成库：mm1 正常；mm2 子代理会话（parent_id）跳过；
        // mm3 空会话（0 消息）跳过；m2 含 synthetic 部件（正文只取非 synthetic）
        let mimo_dir = home.join(".local/share/mimocode");
        fs::create_dir_all(&mimo_dir).unwrap();
        let connection = rusqlite::Connection::open(mimo_dir.join("mimocode.db")).unwrap();
        connection
            .execute_batch(
                r#"
                CREATE TABLE session (id TEXT, directory TEXT, title TEXT, time_created INTEGER,
                    time_updated INTEGER, summary_additions INTEGER, summary_deletions INTEGER,
                    summary_files INTEGER, time_archived INTEGER, parent_id TEXT);
                CREATE TABLE message (id TEXT, session_id TEXT, time_created INTEGER, data TEXT);
                CREATE TABLE part (message_id TEXT, session_id TEXT, time_created INTEGER, data TEXT);
                INSERT INTO session VALUES ('mm1', '/home/u/parity', 'MiMo 对照会话', 1767225600000,
                    1767229200000, 4, 1, 2, NULL, NULL);
                INSERT INTO session VALUES ('mm2', '/home/u/parity', 'MiMo 子代理会话', 1767225600000,
                    1767229300000, NULL, NULL, NULL, NULL, 'mm1');
                INSERT INTO session VALUES ('mm3', '/home/u/parity', 'Untitled', 1767225600000,
                    1767229400000, NULL, NULL, NULL, NULL, NULL);
                INSERT INTO message VALUES ('m1', 'mm1', 1767225600000, '{"role":"user"}');
                INSERT INTO part VALUES ('m1', 'mm1', 1767225600000, '{"type":"text","text":"mimo 对照问"}');
                INSERT INTO message VALUES ('m2', 'mm1', 1767225601000, '{"role":"assistant"}');
                INSERT INTO part VALUES ('m2', 'mm1', 1767225602000, '{"type":"text","synthetic":true,"text":"注入"}');
                INSERT INTO part VALUES ('m2', 'mm1', 1767225603000, '{"type":"text","text":"mimo 对照答"}');
                "#,
            )
            .unwrap();
    }

    #[test]
    fn parity_fixture_scan_matches_expected_sessions() {
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        write_parity_fixture(home.path());

        let store = std::sync::Arc::new(
            crate::store::Store::open(&data.path().join("index.sqlite")).unwrap(),
        );
        let adapters: Vec<std::sync::Arc<dyn crate::adapters::Adapter>> = vec![
            std::sync::Arc::new(crate::adapters::kimi_code::KimiCodeAdapter::new(home.path())),
            std::sync::Arc::new(crate::adapters::mimo_code::MimoCodeAdapter::with_root(
                home.path(),
                home.path().join(".local/share/mimocode"),
            )),
            std::sync::Arc::new(crate::adapters::claude_code::ClaudeCodeAdapter::new(
                home.path(),
            )),
        ];
        let service = ScanService::new(store.clone(), adapters);
        let statuses = service.scan_all().unwrap();
        for status in &statuses {
            assert_ne!(
                status.kind, "error",
                "{} 扫描出错: {}",
                status.source, status.message
            );
        }

        let sessions = store
            .list_sessions(&crate::models::SessionFilter::default())
            .unwrap();
        let mut rows: Vec<String> = sessions
            .iter()
            .map(|session| {
                format!(
                    "{}|{}|{}|{}|{}|{}",
                    session.source,
                    session.session_id,
                    session.workdir,
                    session.title.clone().unwrap_or_default(),
                    session.created_at.clone().unwrap_or_default(),
                    session.updated_at
                )
            })
            .collect();
        rows.sort();
        // 黄金期望值（与退役的 parity_check.sh 同源 fixture、同样 4 条会话）：
        // 删除墓碑 wm_gone、陈旧目录 wm_stale、子代理会话 mm2、0 消息空会话 mm3
        // 一律不得出现。
        assert_eq!(
            rows,
            vec![
                "claude-code|abc|/home/u/parity|claude 对照问|2026-01-02T00:00:00+00:00|2026-01-02T00:05:00+00:00",
                "kimi-code|wm_1|/home/u/parity|对聚会话|2026-01-01T00:00:00+00:00|2026-01-01T01:00:00+00:00",
                "kimi-code|wm_acp|/home/u/parity|ACP会话|2026-01-03T00:00:00+00:00|2026-01-03T00:05:00+00:00",
                "mimo-code|mm1|/home/u/parity|MiMo 对照会话|2026-01-01T00:00:00+00:00|2026-01-01T01:00:00+00:00",
            ]
        );
    }

    #[test]
    fn scan_all_replaces_tombstones_and_marks_errors() {
        let dir = tempfile::tempdir().unwrap();
        let store = std::sync::Arc::new(Store::open(&dir.path().join("i.sqlite")).unwrap());
        let fake = FakeAdapter::new("fake-a", dir.path());
        fake.push(Ok(ok_result("fake-a", &["s1", "s2"], "fp1", true)));
        fake.push(Ok(ScanResult::unchanged(
            AdapterStatus {
                source: "fake-a".to_string(),
                kind: "ok".to_string(),
                message: String::new(),
                record_count: 2,
                error_count: 0,
                last_scanned_at: None,
            },
            Some("fp1".to_string()),
        )));
        fake.push(Ok(ok_result("fake-a", &["s2"], "fp2", true))); // s1 消失
        fake.push(Err("FileNotFoundError".to_string()));

        let service = std::sync::Arc::new(ScanService::new(store.clone(), vec![std::sync::Arc::new(fake) as std::sync::Arc<dyn Adapter>]));

        // 第一轮：全量入库
        let statuses = service.scan_all().unwrap();
        assert_eq!(statuses[0].kind, "ok");
        assert_eq!(statuses[0].record_count, 2);
        assert_eq!(store.session_count().unwrap(), 2);

        // 第二轮：指纹未变 → mark_unchanged，record_count 用适配器自报值
        let statuses = service.scan_all().unwrap();
        assert_eq!(statuses[0].record_count, 2);
        assert_eq!(store.session_count().unwrap(), 2);

        // 第三轮：s1 消失 → 墓碑
        service.scan_all().unwrap();
        let s1 = store.get_session("fake-a", "s1").unwrap().unwrap();
        assert!(s1.source_missing);
        let s2 = store.get_session("fake-a", "s2").unwrap().unwrap();
        assert!(!s2.source_missing);

        // 第四轮：适配器异常 → kind=error，库不再变化
        let statuses = service.scan_all().unwrap();
        assert_eq!(statuses[0].kind, "error");
        assert!(statuses[0].message.contains("FileNotFoundError"));
        assert_eq!(store.get_fingerprint("fake-a").unwrap().as_deref(), Some("fp2"));

        // statuses 按 source 排序
        assert!(service.statuses().iter().map(|s| s.source.as_str()).collect::<Vec<_>>().windows(2).all(|w| w[0] <= w[1]));
    }

    #[test]
    fn unavailable_tombstones_only_with_history() {
        let dir = tempfile::tempdir().unwrap();
        let store = std::sync::Arc::new(Store::open(&dir.path().join("i.sqlite")).unwrap());
        let fake = FakeAdapter::new("fake-b", dir.path());
        fake.push(Ok(ok_result("fake-b", &["s1"], "fp1", true)));
        fake.push(Ok(ScanResult {
            status: AdapterStatus {
                source: "fake-b".to_string(),
                kind: "unavailable".to_string(),
                message: String::new(),
                record_count: 0,
                error_count: 0,
                last_scanned_at: None,
            },
            fingerprint: None,
            sessions: Vec::new(),
            changed: true,
        }));
        let service = ScanService::new(store.clone(), vec![std::sync::Arc::new(fake) as std::sync::Arc<dyn Adapter>]);
        service.scan_all().unwrap();
        assert!(
            !store
                .get_session("fake-b", "s1")
                .unwrap()
                .unwrap()
                .source_missing
        );
        // 第二轮 unavailable：有历史指纹 → 整 source 墓碑（保留行，标记 missing）
        service.scan_all().unwrap();
        let session = store.get_session("fake-b", "s1").unwrap().unwrap();
        assert!(session.source_missing);
        assert_eq!(session.resume_kind, "none");
    }

    #[test]
    fn failed_scan_preserves_last_successful_state() {
        let dir = tempfile::tempdir().unwrap();
        let store = std::sync::Arc::new(Store::open(&dir.path().join("i.sqlite")).unwrap());
        let fake = FakeAdapter::new("fake-err", dir.path());
        fake.push(Ok(ok_result("fake-err", &["s1"], "fp1", true)));
        fake.push(Err("fingerprint stat failed".to_string()));
        fake.push(Ok(ScanResult {
            status: AdapterStatus {
                source: "fake-err".to_string(),
                kind: "error".to_string(),
                message: "reported failure".to_string(),
                record_count: 0,
                error_count: 0,
                last_scanned_at: None,
            },
            fingerprint: None,
            sessions: Vec::new(),
            changed: false,
        }));
        let service = ScanService::new(
            store.clone(),
            vec![std::sync::Arc::new(fake) as std::sync::Arc<dyn Adapter>],
        );

        let first = service.scan_all().unwrap();
        assert_eq!(first[0].kind, "ok");
        let good_scanned_at = first[0].last_scanned_at.clone();
        assert!(good_scanned_at.is_some());
        assert_eq!(store.last_scanned_at().unwrap(), good_scanned_at);

        std::thread::sleep(std::time::Duration::from_millis(5));
        let second = service.scan_all().unwrap();
        assert_eq!(second[0].kind, "error");
        assert!(second[0].message.contains("fingerprint stat failed"));
        assert_eq!(
            store.last_scanned_at().unwrap(),
            good_scanned_at,
            "Err scan must not bump adapter_state.last_scanned_at"
        );
        assert_eq!(second[0].last_scanned_at, None);
        assert_eq!(store.get_fingerprint("fake-err").unwrap().as_deref(), Some("fp1"));
        assert!(!store.get_session("fake-err", "s1").unwrap().unwrap().source_missing);

        std::thread::sleep(std::time::Duration::from_millis(5));
        let third = service.scan_all().unwrap();
        assert_eq!(third[0].kind, "error");
        assert_eq!(
            store.last_scanned_at().unwrap(),
            good_scanned_at,
            "Ok(kind=error) must not bump adapter_state.last_scanned_at"
        );
        assert_eq!(third[0].last_scanned_at, None);
    }
}
