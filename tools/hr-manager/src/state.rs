// src/state.rs —— 界面各线程共享的核心状态。
//
// 后台线程只持有 `Arc<Core>` 和一条 `Sender<UserEvent>`。界面线程（gpui 事件循环）
// 从通道取事件；窗口与控件只能在界面线程碰，所以托盘回调与后台线程都只投递事件。
use crate::scan_job::{CancelSlot, ScanEvent};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;

pub enum UserEvent {
    /// 面板打开时每秒一次：让面板重新读状态
    Refresh,
    /// 面板打开时弹一条 toast
    Toast(String),
    /// 托盘 / 第二个实例请求打开面板
    OpenPanel,
    /// 托盘「重启采集」
    RestartDaemon,
    /// 托盘「开机自启」勾选切换
    ToggleAutostart,
    /// 托盘「退出」
    Quit,
    /// 扫描事件流（原 window.__hr.scanEvent / probeEvent 的等价物）
    Scan(ScanEvent),
    /// 扫描线程终态
    ScanFinished(ScanReport),
}

pub struct ScanReport {
    pub cancelled: bool,
    pub count: usize,
    pub error: Option<String>,
}

pub struct Core {
    /// 向界面事件循环投递事件的通道。
    pub tx: Sender<UserEvent>,
    /// 面板当前开没开（状态轮询线程据此决定要不要推刷新）
    pub panel_open: AtomicBool,
    /// 面板开窗任务在途（窗口还没建成）。open_panel 异步开窗期间再次被调用
    /// （托盘连点、单实例信号连发）就靠它挡住，不会开出第二个面板。
    pub panel_opening: AtomicBool,
    /// display.timeout_ms 的缓存（读配置时刷新），面板算 effective bpm 用
    pub timeout_ms: AtomicU32,
    /// 扫描线程正在跑
    pub scan_running: AtomicBool,
    /// 扫描取消标志（配合 cancel_slot 的 kill 才叫得醒阻塞在读管道上的扫描线程）
    pub scan_stop: AtomicBool,
    pub scan_cancel: CancelSlot,
    /// 扫描期间逐台探测子进程的取消坑位（与 scan_cancel 一起由
    /// scan_job::cancel_scan 强杀）
    pub scan_probe_cancel: CancelSlot,
    /// 扫描正常结束后 daemon 保持停止（等用户选表）。此时若用户不选而离开
    /// （放弃/关面板），要把 daemon 拉回来。
    pub scan_needs_restore: AtomicBool,
    /// true = 有一方在**主动**停或重启 daemon（面板开关/重启、托盘重启采集、
    /// apply_address 等），过渡期的 running→stopped 跳变不许被状态轮询线程
    /// 当成异常退出报警。消费规则：
    ///   * 状态轮询线程发现跳变时 `swap(false)` 消费一次（豁免当次报警）；
    ///   * 操作线程进操作前置 true，操作结束且 daemon 恢复运行后清 false
    ///     （stop 的 Ok = 按计划停下，不清，留给跳变检测消费）；
    ///   * 置位方崩溃漏清的后果只是下一次意外退出少报一次警，可接受。
    pub daemon_stop_expected: AtomicBool,
    /// 旧版计划任务 HuaweiHRDaemon 是否存在（启动时后台查一次，schtasks 可能慢）
    pub old_task: AtomicBool,
}

impl Core {
    pub fn new(tx: Sender<UserEvent>) -> Arc<Core> {
        Arc::new(Core {
            tx,
            panel_open: AtomicBool::new(false),
            panel_opening: AtomicBool::new(false),
            timeout_ms: AtomicU32::new(15_000),
            scan_running: AtomicBool::new(false),
            scan_stop: AtomicBool::new(false),
            scan_cancel: CancelSlot::new(None),
            scan_probe_cancel: CancelSlot::new(None),
            scan_needs_restore: AtomicBool::new(false),
            daemon_stop_expected: AtomicBool::new(false),
            old_task: AtomicBool::new(false),
        })
    }

    /// 请求面板重新读状态。面板未打开时直接丢弃，避免无谓唤醒界面线程。
    pub fn refresh(&self) {
        if self.panel_open.load(Ordering::SeqCst) {
            let _ = self.tx.send(UserEvent::Refresh);
        }
    }

    /// 在面板上弹出一条 toast。面板未打开时直接丢弃。
    pub fn toast(&self, msg: &str) {
        if self.panel_open.load(Ordering::SeqCst) {
            let _ = self.tx.send(UserEvent::Toast(msg.to_string()));
        }
    }

    pub fn set_panel_open(&self, open: bool) {
        self.panel_open.store(open, Ordering::SeqCst);
    }

    pub fn set_panel_opening(&self, opening: bool) {
        self.panel_opening.store(opening, Ordering::SeqCst);
    }
}
