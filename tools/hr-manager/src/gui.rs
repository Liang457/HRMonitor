// src/gui.rs —— gpui 入口：单实例、托盘、原生面板与各后台线程。
//
// # 线程模型
//   * 界面线程：gpui 事件循环，唯一能碰窗口与控件的线程。托盘回调与后台线程
//     只往 std 的 mpsc 通道里投递 [`UserEvent`]，界面侧每 100 ms 取一次。
//   * 状态轮询：1 秒一次无条件探活 + 跳变检测；面板开着才请求刷新。面板自己
//     去读共享内存，不再推 JSON。
//   * 单实例监听：阻塞等命名事件，第二个实例发来信号时请求打开面板。
//   * 慢操作：重启 daemon / 扫描 / 启动 daemon 各自起临时线程，结果经通道回主线程。
//   * 隐藏归还：面板连续不可见满 5 分钟（最小化、藏到别的桌面、没开面板都算）
//     自动关掉面板，下一拍把内存还给系统；计时规则在 hidden_release.rs。
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::component::TitleBar;
use gpui_kit::*;

use crate::autostart;
use crate::daemon_ctl as ctl;
use crate::hidden_release::{self, HiddenRelease};
use crate::names;
use crate::scan_job;
use crate::state::{Core, UserEvent};
use crate::tray;
use crate::ui;
use crate::ui::actions::{self, DaemonAction};
use crate::win;

const UI_TICK_MS: u64 = 100;
/// 面板窗口标题。同时用于「找自己的窗口切深色标题栏」。
const PANEL_TITLE: &str = "BLE 心率";

/// 面板窗口与其实体。关闭窗口即整体释放；隐藏满时限也会被自动关掉
/// （见 hidden_release_tick）。
struct PanelSlot {
    entity: Option<Entity<ui::Panel>>,
    window: Option<AnyWindowHandle>,
}

impl Default for PanelSlot {
    fn default() -> Self {
        Self {
            entity: None,
            window: None,
        }
    }
}

type PanelSlotRef = Rc<RefCell<PanelSlot>>;
type TraySlot = Rc<RefCell<Option<tray::Tray>>>;

/// 启动程序并进入 gpui 事件循环。
pub fn run(minimized: bool) -> i32 {
    // ---- 单实例。已有实例在跑：把「打开面板」的信号发过去，本次退出。
    // 互斥体句柄故意握到进程退出——它就是「我还在跑」的凭证。
    let self_mutex = unsafe {
        win::CreateMutexW(
            std::ptr::null_mut(),
            1,
            win::wide(names::MANAGER_MUTEX).as_ptr(),
        )
    };
    if self_mutex.is_null() {
        eprintln!("创建单实例互斥体失败（错误码 {}）", unsafe {
            win::GetLastError()
        });
        return 1;
    }
    if unsafe { win::GetLastError() } == win::ERROR_ALREADY_EXISTS {
        unsafe { win::CloseHandle(self_mutex) };
        // 第一实例可能还在启动早期（事件还没建好），短重试几次
        let mut ev = std::ptr::null_mut();
        for _ in 0..5 {
            ev = unsafe {
                win::OpenEventW(
                    win::EVENT_MODIFY_STATE | win::SYNCHRONIZE,
                    0,
                    win::wide(names::MANAGER_OPEN_EVENT).as_ptr(),
                )
            };
            if !ev.is_null() {
                break;
            }
            unsafe { win::Sleep(200) };
        }
        if !ev.is_null() {
            unsafe { win::SetEvent(ev) };
            unsafe { win::CloseHandle(ev) };
        }
        return 0;
    }

    let (tx, rx) = channel::<UserEvent>();
    let core = Core::new(tx.clone());

    // 上次在扫描中死掉的话，daemon 还停着：看到恢复标记就把它拉回来。
    scan_job::restore_pending();

    // 开机兜底：开机自启只拉起 manager 本身，daemon 靠这里带起来。
    // 兜底只在 manager 启动时做一次；daemon 运行中被异常关闭只 toast 提示，
    // 不再自动重启。ctl::start 最长等 8 秒，丢后台线程别卡主循环。
    {
        let core2 = core.clone();
        std::thread::spawn(move || {
            if !ctl::running() {
                if let Err(e) = ctl::start() {
                    core2.toast(&e);
                }
            }
        });
    }

    gpui_kit::application()
        // 全部图标都进资源表：默认包只有组件库自用的一小组，导航里的
        // Puzzle 等图标不在其中，会渲染成空白。
        .with_assets(gpui_kit::assets::AllAssets)
        // 托盘应用：关掉面板窗口后进程必须继续驻留。
        .with_quit_mode(QuitMode::Explicit)
        .run(move |cx| {
            gpui_kit::init(cx);
            ui::init(cx);

            // 托盘。创建失败不致命：退化为「纯面板」模式，面板关闭即退出。
            let tray_slot: TraySlot = Rc::new(RefCell::new(None));
            match tray::build(tx.clone()) {
                Ok(t) => *tray_slot.borrow_mut() = Some(t),
                Err(e) => eprintln!("{}（继续运行，但托盘不可用）", e),
            }

            let slot: PanelSlotRef = Rc::new(RefCell::new(PanelSlot::default()));
            let open_on_start = !minimized || tray_slot.borrow().is_none();
            if open_on_start {
                open_panel(cx, &core, &slot, &tray_slot);
            }

            spawn_status_thread(core.clone());
            spawn_open_event_thread(core.clone());
            spawn_old_task_probe(core.clone());

            // 关闭窗口：清除面板句柄，跑扫描善后。无托盘时最后一个窗口关掉就退出。
            {
                let slot = slot.clone();
                let tray_slot = tray_slot.clone();
                let core = core.clone();
                cx.on_window_closed(move |cx, window_id| {
                    let same_window =
                        slot.borrow().window.map(|w| w.window_id()) == Some(window_id);
                    if same_window {
                        panel_closed(cx, &core, &slot, &tray_slot);
                    }
                    // 开窗在途（窗口已建成、槽位还没写）时这里匹配不上：开窗任务在
                    // 提交槽位前确认窗口还在，已关就自己走 panel_closed。
                })
                .detach();
            }

            // 退出时确保扫描子进程和探测子进程被杀（幂等）。
            {
                let core = core.clone();
                cx.on_app_quit(move |_| {
                    scan_job::cancel_scan(&core);
                    async {}
                })
                .detach();
            }

            let loop_core = core.clone();
            let loop_slot = slot.clone();
            let loop_tray = tray_slot.clone();
            let rx: Receiver<UserEvent> = rx;
            let mut last_slow = Instant::now();
            // 面板隐藏计时从进程启动算起：--minimized 启动后没开过面板，满时限也归还一次
            let mut release_state = HiddenRelease::new(Instant::now());
            cx.spawn(async move |cx: &mut AsyncApp| loop {
                cx.background_executor()
                    .timer(Duration::from_millis(UI_TICK_MS))
                    .await;

                let events: Vec<UserEvent> = rx.try_iter().collect();
                let due_slow = last_slow.elapsed() >= Duration::from_secs(1);
                if due_slow {
                    last_slow = Instant::now();
                }
                cx.update(|app| {
                    for event in events {
                        match event {
                            UserEvent::Refresh => refresh_panel(app, &loop_slot),
                            UserEvent::Toast(message) => {
                                push_toast(app, &loop_slot, &message);
                            }
                            UserEvent::OpenPanel => {
                                open_panel(app, &loop_core, &loop_slot, &loop_tray);
                            }
                            UserEvent::RestartDaemon => {
                                actions::spawn_daemon(&loop_core, DaemonAction::Restart);
                            }
                            UserEvent::ToggleAutostart => {
                                toggle_autostart(&loop_core, &loop_tray);
                            }
                            UserEvent::Quit => quit(app, &loop_core),
                            UserEvent::Scan(ev) => {
                                if let Some(entity) = panel_entity(&loop_slot) {
                                    entity.update(app, |panel, cx| {
                                        panel.on_scan_event(ev, cx);
                                    });
                                }
                            }
                            UserEvent::ScanFinished(rep) => {
                                if let Some(entity) = panel_entity(&loop_slot) {
                                    entity.update(app, |panel, cx| {
                                        panel.on_scan_finished(rep, cx);
                                    });
                                }
                            }
                        }
                    }

                    if let Some(entity) = panel_entity(&loop_slot) {
                        entity.update(app, |panel, cx| panel.tick(cx));
                    }
                    if due_slow {
                        slow_tasks(&loop_tray);
                        hidden_release_tick(
                            app,
                            &loop_slot,
                            &loop_tray,
                            &loop_core,
                            &mut release_state,
                        );
                    }
                });
            })
            .detach();
        });

    // 进程由 gpui 在退出时结束；正常路径不会走到这里。
    0
}

fn panel_entity(slot: &PanelSlotRef) -> Option<Entity<ui::Panel>> {
    slot.borrow().entity.clone()
}

/// 打开面板；若已打开则把它提到前台。
///
/// 开窗是异步的：`gpui_kit::open_window` 自 gpui-kit 0.13 起返回 Task，这里用
/// cx.spawn 等它完成。窗口建成之前 PanelSlot 还是空的，在途期间再次调用本函数
/// （托盘连点、单实例信号连发、启动回调与托盘事件撞在一起）靠 `Core::panel_opening`
/// 挡回去，不然会开出第二个面板。
fn open_panel(cx: &mut App, core: &Arc<Core>, slot: &PanelSlotRef, tray_slot: &TraySlot) {
    if let Some(window) = slot.borrow().window {
        let _ = window.update(cx, |_, window, _| window.activate_window());
        return;
    }
    if core
        .panel_opening
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }

    let mut options = WindowOptions {
        window_bounds: Some(WindowBounds::centered(None, size(px(920.0), px(720.0)), cx)),
        window_min_size: Some(size(px(760.0), px(560.0))),
        app_id: Some("HRMonitor.Manager".into()),
        window_background: if win::mica_supported() {
            WindowBackgroundAppearance::MicaBackdrop
        } else {
            WindowBackgroundAppearance::Opaque
        },
        ..TitleBar::window_options()
    };
    // 自绘标题行，但任务栏和 Alt+Tab 仍需要窗口标题。
    if let Some(titlebar) = options.titlebar.as_mut() {
        titlebar.title = Some(PANEL_TITLE.into());
    }
    let core2 = core.clone();
    let task = gpui_kit::open_window(options, cx, move |window, cx| {
        // 每次打开面板都重新读系统深浅色，用户切换主题后重开即生效。
        ui::theme::apply(ui::theme::system_mode(), Some(&mut *window), cx);
        cx.new(|cx| ui::Panel::new(core2, window, cx))
    });
    // Task 完成前被丢弃会取消开窗，所以必须 spawn 等它，不能丢；spawn 出来的
    // Future 要 'static，core、slot、tray_slot 都先 clone 再 move 进去。
    let core = Arc::clone(core);
    let slot = slot.clone();
    let tray_slot = tray_slot.clone();
    cx.spawn(async move |cx: &mut AsyncApp| {
        match task.await {
            Ok((window, entity)) => {
                // 窗口可能在任务排到之前就被关掉：那时槽位还空着，on_window_closed
                // 认不出它。提交前先确认窗口还在窗口表里；不在就走同一条关闭善后，
                // 不能把已关闭的窗口写进槽位，否则面板永久打不开。
                if cx.update(|app| app.windows().contains(&window)) {
                    *slot.borrow_mut() = PanelSlot {
                        entity: Some(entity),
                        window: Some(window),
                    };
                    // 圆角是 DWM 的事，gpui 不管；按窗口标题找回 hwnd 再设偏好。
                    win::round_panel_corners(PANEL_TITLE);
                    core.set_panel_open(true);
                } else {
                    cx.update(|app| panel_closed(app, &core, &slot, &tray_slot));
                }
            }
            Err(e) => eprintln!("面板打开失败：{}", e),
        }
        core.set_panel_opening(false);
    })
    .detach();
}

/// 把最新状态同步到面板实体。
fn refresh_panel(cx: &mut App, slot: &PanelSlotRef) {
    if let Some(entity) = panel_entity(slot) {
        entity.update(cx, |panel, cx| {
            panel.sync(cx);
            panel.tick(cx);
            cx.notify();
        });
    }
}

/// 向面板推一条 toast。面板未打开时忽略。
fn push_toast(cx: &mut App, slot: &PanelSlotRef, message: &str) {
    if let Some(entity) = panel_entity(slot) {
        entity.update(cx, |panel, cx| {
            panel.toast(message);
            cx.notify();
        });
    }
}

/// 面板关闭后的扫描善后（与窗口销毁绑定，托盘退出路径也复用）。
fn close_panel_cleanup(core: &Arc<Core>) {
    if core.scan_running.swap(false, Ordering::SeqCst) {
        // 置取消标志 + 强杀扫描与探测两个子进程；扫描线程的取消分支会恢复 daemon
        scan_job::cancel_scan(core);
    }
    if core.scan_needs_restore.swap(false, Ordering::SeqCst) {
        let core2 = core.clone();
        std::thread::spawn(move || {
            if ctl::running() {
                scan_job::clear_marker();
                return;
            }
            if let Err(e) = ctl::start() {
                // 进程可能正在退出，这条 toast 未必有机会显示；标志放回去，
                // 标记文件还在，下次启动 manager 会再试
                core2.scan_needs_restore.store(true, Ordering::SeqCst);
                core2.toast(&format!("hr-daemon 自动启动失败：{}", e));
            } else {
                scan_job::clear_marker();
            }
        });
    }
}

/// 面板窗口关闭后的善后：清槽位、复位 panel_open、跑扫描清理，无托盘且没有
/// 别的窗口就退出。窗口关闭回调与开窗任务（提交槽位前发现窗口已关）共用同一段。
fn panel_closed(cx: &mut App, core: &Arc<Core>, slot: &PanelSlotRef, tray_slot: &TraySlot) {
    *slot.borrow_mut() = PanelSlot::default();
    core.set_panel_open(false);
    close_panel_cleanup(core);
    if tray_slot.borrow().is_none() && cx.windows().is_empty() {
        cx.quit();
    }
}

fn toggle_autostart(core: &Arc<Core>, tray_slot: &TraySlot) {
    let enabled = autostart::get().is_some();
    match actions::set_autostart(!enabled) {
        Ok(()) => {
            if let Some(tray) = tray_slot.borrow().as_ref() {
                tray.sync_autostart(!enabled);
            }
            core.toast(if enabled {
                "已关闭开机自启"
            } else {
                "已开启开机自启，登录后只在托盘运行"
            });
        }
        Err(e) => core.toast(&e),
    }
}

/// 退出：先确保扫描子进程收手，再请求 gpui 结束进程。
fn quit(cx: &mut App, core: &Arc<Core>) {
    scan_job::cancel_scan(core);
    cx.quit();
}

/// 每秒一轮的慢杂务：托盘「开机自启」勾选与注册表对齐。
fn slow_tasks(tray_slot: &TraySlot) {
    if let Some(tray) = tray_slot.borrow().as_ref() {
        tray.sync_autostart(autostart::get().is_some());
    }
}

/// 每秒一轮：面板连续不可见满时限就关掉面板、归还内存（计时规则见 hidden_release.rs）。
///
/// 「不可见」= 没有面板窗口，或 gpui 判定窗口不可见：最小化、被隐藏、切到别的
/// 虚拟桌面；被别的窗口挡住仍算可见。两种情况不关面板、只归还内存：没有托盘
/// （纯面板模式，最后一个窗口关掉即退出）；扫描进行中或扫完等用户选表（关闭
/// 善后会取消扫描、恢复 daemon，自动关面板等于替用户放弃扫描）。
fn hidden_release_tick(
    cx: &mut App,
    slot: &PanelSlotRef,
    tray_slot: &TraySlot,
    core: &Arc<Core>,
    state: &mut HiddenRelease,
) {
    let window = slot.borrow().window;
    let visible = match window {
        Some(window) => window
            .update(cx, |_, window, _| window.is_visible())
            .unwrap_or(false),
        None => false,
    };
    if !state.due(Instant::now(), visible, hidden_release::limit()) {
        return;
    }
    let scanning = core.scan_running.load(Ordering::SeqCst)
        || core.scan_needs_restore.load(Ordering::SeqCst);
    if tray_slot.borrow().is_some() && !scanning {
        if let Some(window) = window {
            // 与用户关闭面板同一条路：on_window_closed 清 PanelSlot、跑关闭善后。
            // 归还内存排到下一拍——窗口的堆对象要到 update 结束才释放，同一拍
            // 先归还会漏掉它们。所以这里直接 return，本轮不再碰面板实体。
            let _ = window.update(cx, |_, window, _| window.remove_window());
            return;
        }
    }
    win::trim_process_memory();
    state.mark_released();
}

// ---------------------------------------------------------------- 后台线程

fn spawn_status_thread(core: Arc<Core>) {
    std::thread::spawn(move || {
        // 上一轮 daemon 存活态；None = 第一轮只建基线，不报警
        let mut prev_running: Option<bool> = None;
        loop {
            unsafe { win::Sleep(1000) };
            // 探活无条件做：互斥体探测很便宜，面板没开时 daemon 没了也得知道，
            // 等面板打开后跳变检测才有基线
            let daemon = ctl::running();
            if prev_running == Some(true) && !daemon {
                // running→stopped 跳变。三张豁免票：扫描在跑（扫描自己会停
                // daemon 并负责拉回）、扫描欠恢复（粘滞标志）、有一方在主动
                // 停/重启（daemon_stop_expected，swap 消费一次）。都不成立才
                // 是被关闭或异常退出——新政策只提示，不自动重启。
                let expected = core.scan_running.load(Ordering::SeqCst)
                    || core.scan_needs_restore.load(Ordering::SeqCst)
                    || core.daemon_stop_expected.swap(false, Ordering::SeqCst);
                if !expected {
                    core.toast("hr-daemon 已退出（被关闭或异常），未自动重启");
                }
            }
            prev_running = Some(daemon);
            if core.panel_open.load(Ordering::SeqCst) {
                core.refresh();
            }
        }
    });
}

fn spawn_open_event_thread(core: Arc<Core>) {
    std::thread::spawn(move || {
        let ev = unsafe {
            win::CreateEventW(
                std::ptr::null_mut(),
                0,
                0,
                win::wide(names::MANAGER_OPEN_EVENT).as_ptr(),
            )
        };
        if ev.is_null() {
            return;
        }
        loop {
            let r = unsafe { win::WaitForSingleObject(ev, win::INFINITE) };
            if r == win::WAIT_OBJECT_0 {
                let _ = core.tx.send(UserEvent::OpenPanel);
            } else {
                // WAIT_FAILED 之类的意外返回：睡一觉再试，别忙等空转
                unsafe { win::Sleep(1000) };
            }
        }
    });
}

fn spawn_old_task_probe(core: Arc<Core>) {
    std::thread::spawn(move || {
        let exists = autostart::old_task_exists();
        core.old_task.store(exists, Ordering::SeqCst);
    });
}
