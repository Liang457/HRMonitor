//! 面板动作：原 `ipc.rs` 里与界面无关的业务实现。
//!
//! 页面命令层已经删除，面板控件直接调用这里的函数。语义与原 IPC 处理保持一致：
//! 启停 daemon、扫描与选表在后台线程执行，结果用 toast 或事件回报。

use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::Arc;

use crate::autostart;
use crate::config;
use crate::daemon_ctl as ctl;
use crate::integrations;
use crate::scan_job;
use crate::state::{Core, ScanReport, UserEvent};
use crate::win;

/// 面板初始化与「恢复默认」后重新读取的一份配置快照。
pub struct ConfigSnapshot {
    /// 按 `config::FIELDS` 顺序的 `(键, get_raw 值)`。
    pub fields: Vec<(&'static str, String)>,
    pub ini_path: String,
    pub ini_exists: bool,
    pub daemon_exe: String,
    pub daemon_running: bool,
    pub autostart: bool,
    pub old_task: bool,
    pub log_dir: String,
    pub version: &'static str,
}

pub enum DaemonAction {
    Start,
    Stop,
    Restart,
}

/// 读配置、注册表与 daemon 状态。读 ini 比寄存器慢，但只在面板初始化和
/// 恢复默认后调用，不放在每次刷新里。
pub fn load_config(core: &Arc<Core>) -> Result<ConfigSnapshot, String> {
    let (cfg, path, exists) = config::load()?;
    let fields = config::FIELDS
        .iter()
        .map(|f| (f.key, cfg.get_raw(f.key).unwrap_or_default()))
        .collect();
    // 状态卡算 effective bpm 用的超时从这里刷新。
    core.timeout_ms
        .store(cfg.timeout_ms as u32, Ordering::SeqCst);
    Ok(ConfigSnapshot {
        fields,
        ini_path: path.display().to_string(),
        ini_exists: exists,
        daemon_exe: ctl::daemon_path().display().to_string(),
        daemon_running: ctl::running(),
        autostart: autostart::get().is_some(),
        old_task: core.old_task.load(Ordering::SeqCst),
        log_dir: config::exe_dir().join("log").display().to_string(),
        version: env!("CARGO_PKG_VERSION"),
    })
}

/// 一次提交一批值：逐项校验，全部合法才写文件。
///
/// load→改→save 全程持锁：别的线程同时保存时不会读出半新半旧再写回去。
pub fn save_config(core: &Arc<Core>, values: &[(&str, String)]) -> Result<(), String> {
    let _guard = config::ini_lock();
    let (mut cfg, path, _) = config::load()?;
    for (k, v) in values {
        cfg.set(k, v).map_err(|e| format!("{}：{}", k, e))?;
    }
    config::save(&cfg, &path)?;
    core.timeout_ms
        .store(cfg.timeout_ms as u32, Ordering::SeqCst);
    Ok(())
}

/// 用默认配置覆盖 ini，并刷新内存里的超时值。
pub fn reset_config(core: &Arc<Core>) -> Result<(), String> {
    let default = config::Config::default();
    let timeout = default.timeout_ms as u32;
    let _guard = config::ini_lock();
    let (_, path, _) = config::load()?;
    config::save(&default, &path)?;
    core.timeout_ms.store(timeout, Ordering::SeqCst);
    Ok(())
}

/// 启停 daemon。操作前置「过渡中」标志，状态轮询线程不会把过渡期的
/// running→stopped 跳变当成异常退出报警。
pub fn spawn_daemon(core: &Arc<Core>, action: DaemonAction) {
    let core2 = core.clone();
    std::thread::spawn(move || {
        core2.daemon_stop_expected.store(true, Ordering::SeqCst);
        let result = match action {
            DaemonAction::Start => ctl::start().map(|_| "已启动 hr-daemon".to_string()),
            DaemonAction::Stop => ctl::stop().map(|_| "已停止 hr-daemon".to_string()),
            DaemonAction::Restart => ctl::restart(),
        };
        // daemon 恢复运行才清标志；stop 的 Ok 是按计划停下，留给跳变检测消费。
        if result.is_ok() && ctl::running() {
            core2.daemon_stop_expected.store(false, Ordering::SeqCst);
        }
        match result {
            Ok(msg) => core2.toast(&msg),
            Err(e) => core2.toast(&e),
        }
    });
}

/// 扫描 10 秒。防重入在置位 `scan_running` 时完成；事件经通道推给面板。
pub fn spawn_scan(core: &Arc<Core>, secs: u32) {
    if core.scan_running.swap(true, Ordering::SeqCst) {
        core.toast("扫描正在进行");
        return;
    }
    let core2 = core.clone();
    std::thread::spawn(move || {
        core2.scan_stop.store(false, Ordering::SeqCst);
        let tx = core2.tx.clone();
        // standalone=false：面板路径拉回的 daemon 带默认 manager 监视
        let out = scan_job::run_scan(
            secs,
            &core2.scan_stop,
            &core2.scan_cancel,
            &core2.scan_probe_cancel,
            false,
            |ev| {
                let _ = tx.send(UserEvent::Scan(ev));
            },
        );
        core2.scan_running.store(false, Ordering::SeqCst);

        if let Some(e) = &out.error {
            // 失败：停了没拉回来的（本次或上次扫描留下的）都就地兜底
            if out.stopped_daemon && !out.daemon_restored {
                core2.scan_needs_restore.store(true, Ordering::SeqCst);
            }
            if let Err(e2) = restore_daemon_if_needed(&core2) {
                core2.toast(&e2);
            }
            core2.toast(e);
            let _ = core2.tx.send(UserEvent::ScanFinished(ScanReport {
                cancelled: false,
                count: out.count,
                error: Some(e.clone()),
            }));
            return;
        }
        if out.cancelled {
            // 取消 = 放弃：立即恢复。本次停的 run_scan 已经拉过；
            // 没拉成、或上次扫描留下的停止态由这里兜底。
            if out.stopped_daemon && !out.daemon_restored {
                core2.scan_needs_restore.store(true, Ordering::SeqCst);
            }
            if let Err(e2) = restore_daemon_if_needed(&core2) {
                core2.toast(&e2);
            }
            let _ = core2.tx.send(UserEvent::ScanFinished(ScanReport {
                cancelled: true,
                count: out.count,
                error: None,
            }));
            return;
        }
        // 正常扫完：daemon 保持停止等用户选表（标志/标记都留着）。
        // 面板已经没了就没人来选了——直接恢复，别把标志留给空气。
        if out.stopped_daemon {
            core2.scan_needs_restore.store(true, Ordering::SeqCst);
            if !core2.panel_open.load(Ordering::SeqCst) {
                if let Err(e2) = restore_daemon_if_needed(&core2) {
                    core2.toast(&e2);
                }
            }
        }
        let _ = core2.tx.send(UserEvent::ScanFinished(ScanReport {
            cancelled: false,
            count: out.count,
            error: None,
        }));
    });
}

/// 用户点了「取消」：置位并强杀扫描/探测两个子进程。
pub fn cancel_scan(core: &Arc<Core>) {
    scan_job::cancel_scan(core);
}

/// 用户看完结果没选：把 daemon 拉回来。
pub fn spawn_discard_scan(core: &Arc<Core>) {
    let core2 = core.clone();
    std::thread::spawn(move || {
        if let Err(e) = restore_daemon_if_needed(&core2) {
            core2.toast(&e);
            core2.toast("hr-daemon 启动失败，可点启动重试");
        }
    });
}

/// 选定手表：保存地址并重启 daemon。
pub fn spawn_apply_address(core: &Arc<Core>, mac: String) {
    let core2 = core.clone();
    std::thread::spawn(move || {
        // 保存地址必然重启 daemon：先立「过渡中」标志，别让重启的停顿
        // 被状态轮询当成异常退出报了警
        core2.daemon_stop_expected.store(true, Ordering::SeqCst);
        // 选表即扫描终止：计时没到就点了设备时扫描还在跑，不取消的话
        // 扫描线程稍后照常吐 done，面板会冒出过期的「扫描完成」和放弃按钮，
        // 还会把粘滞标志置回去。
        if core2.scan_running.load(Ordering::SeqCst) {
            scan_job::cancel_scan(&core2);
        }
        let result = (|| -> Result<(String, String), String> {
            let mut note = String::new();
            {
                // 锁只护住 load→set→save 事务；restart 最长能卡 20 秒，
                // 别抱着 ini 锁等它收尾
                let _guard = config::ini_lock();
                let (mut cfg, path, _) = config::load()?;
                if cfg.demo {
                    cfg.demo = false;
                    note = "，已关闭模拟心率源".to_string();
                }
                cfg.set("address", &mac)?;
                config::save(&cfg, &path)?;
            }
            let msg = ctl::restart()?;
            Ok((msg, note))
        })();
        match result {
            // 重启成功 = daemon 已经在跑，扫描留下的「欠恢复」一笔勾销
            Ok((msg, note)) => {
                core2.daemon_stop_expected.store(false, Ordering::SeqCst);
                core2.scan_needs_restore.store(false, Ordering::SeqCst);
                scan_job::clear_marker();
                core2.toast(&format!("{} 已保存并重启 hr-daemon{}", msg, note));
            }
            Err(e) => core2.toast(&e),
        }
    });
}

/// 写或删 HKCU Run 键。返回给人看的中文错误。
pub fn set_autostart(enabled: bool) -> Result<(), String> {
    if enabled {
        autostart::enable()
    } else {
        autostart::disable()
    }
}

/// 打开日志目录。还没跑过 daemon 时目录不存在，先建出来。
pub fn open_logs() -> Result<(), String> {
    let dir = config::exe_dir().join("log");
    let _ = std::fs::create_dir_all(&dir);
    open_in_explorer(&dir)
}

/// 打开本程序的 plugins 目录。
pub fn open_plugins_dir() -> Result<(), String> {
    open_in_explorer(&config::exe_dir().join("plugins"))
}

/// 打开某个宿主的插件目录（目录取 json 的 dir，留空按常见位置探测）。
pub fn open_host_dir(file: &str) -> Result<(), String> {
    integrations::host_plugin_dir(file).and_then(|d| open_in_explorer(&d))
}

/// 列出 plugins\*.json。
pub fn list_integrations() -> Vec<integrations::ListItem> {
    integrations::list()
}

/// 把宿主目录写回对应 json。
pub fn set_integration_dir(file: &str, dir: &str) -> Result<(), String> {
    integrations::set_dir(file, dir)
}

/// daemon 因扫描停着（粘滞标志）→ 就地拉回来。成功清标志；已经在跑只清标志
/// （比如 run_scan 内部已经恢复过）；失败把标志放回去，留给 close_panel /
/// 下次启动重试，并返回错误让调用方决定怎么提示。
fn restore_daemon_if_needed(core: &Arc<Core>) -> Result<(), String> {
    if !core.scan_needs_restore.swap(false, Ordering::SeqCst) {
        return Ok(());
    }
    if ctl::running() {
        scan_job::clear_marker();
        return Ok(());
    }
    match ctl::start() {
        Ok(()) => {
            scan_job::clear_marker();
            Ok(())
        }
        Err(e) => {
            core.scan_needs_restore.store(true, Ordering::SeqCst);
            Err(e)
        }
    }
}

/// 用资源管理器打开一个目录。目录不存在先报出来，免得弹一个莫名奇妙的信息窗口。
fn open_in_explorer(dir: &Path) -> Result<(), String> {
    if !dir.is_dir() {
        return Err(format!("目录不存在：{}", dir.display()));
    }
    let d = win::wide(&dir.display().to_string());
    let verb = win::wide("open");
    let rc = unsafe {
        win::ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            d.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            win::SW_SHOWNORMAL,
        )
    };
    if rc > 32 {
        Ok(())
    } else {
        Err("打开文件夹失败".to_string())
    }
}
