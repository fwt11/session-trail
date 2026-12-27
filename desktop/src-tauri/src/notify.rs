//! 桌面通知（零新依赖）：Linux 走 freedesktop Notifications（zbus 已有依赖），
//! 其他平台暂不实现——Windows/macOS 待真机验证阶段接 tauri notification 插件。
//!
//! 动机（2026-12-08）：审批请求只有侧栏锈红小徽标 + 线程内轮询卡两个入口，
//! 用户盯着对话流只看到"停了"，5 分钟后回合被审批超时杀掉还以为 agent 自己停了。
//! 通知失败只记日志——审批仍有徽标与卡片兜底，绝不能因通知失败影响回合。

/// 应用身份 = 已安装 .desktop 文件的 basename（session-trail-desktop.desktop）。
///
/// 必须与 package.sh 写出的桌面项一致：Deepin 通知服务（dde-shell 的
/// org.deepin.dde.Notification1）拿 app_name 去应用管理器查，**查不到就回退到
/// "发送进程所属的应用"**——而我们若不是从 uTools 内部启动、发送方又恰好属于某个
/// 已注册应用，通知就会被署成那个应用的名字（实测曾全部署成 "uTools"）。
/// 实测结论：app_name 命中桌面项 id 时显示为 "Agent 足迹"，与启动方式无关；
/// app_icon 与 desktop-entry hint 都不参与署名判定。
#[cfg_attr(not(target_os = "linux"), allow(dead_code))] // 非 Linux 平台只有测试引用
const APP_ID: &str = "session-trail-desktop";

/// 发一条桌面通知；成功返回 true。app_name/app_icon 固定为已安装桌面项的 id，
/// title 为线程标题，body 为审批标题。
pub async fn send_approval(title: &str, body: &str) -> bool {
    #[cfg(target_os = "linux")]
    {
        send_freedesktop(title, body).await
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (title, body);
        crate::logging::info("notify: desktop notification not implemented on this platform yet");
        false
    }
}

#[cfg(target_os = "linux")]
async fn send_freedesktop(title: &str, body: &str) -> bool {
    use zbus::zvariant::Value;
    let connection = match zbus::connection::Builder::session() {
        Ok(builder) => match builder.build().await {
            Ok(connection) => connection,
            Err(error) => {
                crate::logging::warn(&format!("notify: session bus unavailable: {error}"));
                return false;
            }
        },
        Err(error) => {
            crate::logging::warn(&format!("notify: session bus unavailable: {error}"));
            return false;
        }
    };
    let call = connection
        .call_method(
            Some("org.freedesktop.Notifications"),
            "/org/freedesktop/Notifications",
            Some("org.freedesktop.Notifications"),
            "Notify",
            &(
                APP_ID,
                0u32, // replaces_id
                APP_ID, // app_icon
                title,
                body,
                Vec::<String>::new(),            // actions
                std::collections::HashMap::<String, Value>::new(), // hints
                10_000i32,                       // expire_timeout ms
            ),
        )
        .await;
    match call {
        Ok(_) => true,
        Err(error) => {
            crate::logging::warn(&format!("notify: {error}"));
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::APP_ID;

    /// 通知署名完全依赖 app_name 命中已安装桌面项的 id：查不到时通知服务会回退到
    /// "发送进程所属的应用"，于是从 uTools 启动的通知会被署成 uTools。
    /// 改 .desktop 文件名而不改 APP_ID，会静默把通知署名改回别的应用。
    #[test]
    fn app_id_matches_packaged_desktop_entry() {
        let script = include_str!("../package.sh");
        let path = script
            .lines()
            .filter_map(|line| line.split('"').find(|part| part.ends_with(".desktop")))
            .next()
            .expect("package.sh 应写出 .desktop 文件");
        let id = path
            .rsplit('/')
            .next()
            .expect("桌面项应有文件名")
            .strip_suffix(".desktop")
            .expect("桌面项名应以 .desktop 结尾");
        assert_eq!(id, APP_ID, "通知 APP_ID 必须等于打包出的 .desktop 文件名");
    }
}
