//! gpui-kit 原生面板：结构与配色对应原 Material Theme Builder 导出令牌。
//!
//! 面板不再有页面脚本与 IPC。所有数据由面板自己读（配置、共享内存、注册表），
//! 所有动作直接调用 [`actions`] 里的函数；托盘与后台线程通过
//! [`crate::state::UserEvent`] 驱动界面刷新。

pub mod actions;
pub mod palette;
pub mod theme;

use std::collections::{BTreeMap, HashSet};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::component::button::*;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::progress::Progress;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::{
    h_flex, v_flex, Disableable as _, Sizable as _, Theme, ThemeMode, WindowExt as _,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::autostart;
use crate::daemon_ctl as ctl;
use crate::scan_job::ScanEvent;
use crate::shared_mem;
use crate::state::{Core, ScanReport};

use palette::Palette;

/// 顶栏爱心，暗色 primary 直接写进 SVG。
const HEART_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><path fill="#FFB2B7" d="M16 29C9 23 2 17.5 2 10.8 2 6 5.6 3 9.6 3c2.6 0 5 1.3 6.4 3.6C17.4 4.3 19.8 3 22.4 3 26.4 3 30 6 30 10.8c0 6.7-7 12.2-14 18.2z"/></svg>"##;

/// 配置表单里的一项：控件类型、说明与副文案。
struct FieldUi {
    key: &'static str,
    bool_switch: bool,
    desc: &'static str,
    sub: &'static str,
}

/// 与原面板 `entry.js` 的 FIELDS 表一致，顺序就是 `config::FIELDS` 的顺序。
const FIELDS_UI: [FieldUi; 9] = [
    FieldUi {
        key: "demo",
        bool_switch: true,
        desc: "模拟心率源",
        sub: "不用手表，心率在 60 到 180 间随机变化",
    },
    FieldUi {
        key: "address",
        bool_switch: false,
        desc: "手表 MAC",
        sub: "留空则不连接",
    },
    FieldUi {
        key: "scan_timeout",
        bool_switch: false,
        desc: "扫描超时",
        sub: "毫秒",
    },
    FieldUi {
        key: "backoff_min",
        bool_switch: false,
        desc: "重连退避下限",
        sub: "秒",
    },
    FieldUi {
        key: "backoff_max",
        bool_switch: false,
        desc: "重连退避上限",
        sub: "秒，不小于下限",
    },
    FieldUi {
        key: "timeout",
        bool_switch: false,
        desc: "数据超时",
        sub: "毫秒，超时后显示 --",
    },
    FieldUi {
        key: "refresh",
        bool_switch: false,
        desc: "刷新周期",
        sub: "毫秒",
    },
    FieldUi {
        key: "log_kb",
        bool_switch: false,
        desc: "日志文件上限",
        sub: "KB",
    },
    FieldUi {
        key: "debug",
        bool_switch: true,
        desc: "日志打印每条心率",
        sub: "仅排查时开启",
    },
];

/// 状态卡的状态种类，对应原面板的 `status` 字符串。
#[derive(Clone, Copy, PartialEq, Eq)]
enum StatusKind {
    Ok,
    Connecting,
    Timeout,
    NoData,
    Off,
}

impl StatusKind {
    fn text(self) -> &'static str {
        match self {
            StatusKind::Ok => "采集中",
            StatusKind::Connecting => "连接中或等待重连",
            StatusKind::Timeout => "数据超时",
            StatusKind::NoData => "无数据，未配置手表或未连接",
            StatusKind::Off => "hr-daemon 未运行",
        }
    }
}

#[derive(Clone)]
struct Status {
    daemon: bool,
    bpm: i32,
    kind: StatusKind,
    device: String,
    age_sec: u64,
}

impl Default for Status {
    fn default() -> Self {
        Self {
            daemon: false,
            bpm: -1,
            kind: StatusKind::Off,
            device: String::new(),
            age_sec: 0,
        }
    }
}

/// 扫描列表里的一台设备。
#[derive(Clone)]
struct ScanDevice {
    mac: String,
    name: String,
    /// None = 还没识别到；Some(-1) = 识别完仍没读到；Some(v) = 实时心率。
    bpm: Option<i32>,
}

/// 插件接入区的一条数据。
#[derive(Clone)]
enum IntegItem {
    Ok {
        file: String,
        name: String,
        steps: Vec<String>,
        note: String,
        dir: String,
        dll_present: bool,
    },
    Err {
        file: String,
        error: String,
    },
}

/// 面板视图。一个窗口对应一个实体，关闭窗口即整体释放。
pub struct Panel {
    core: Arc<Core>,
    tab: usize,

    reader: shared_mem::Reader,
    status: Status,
    /// 开关的目标态与开始时刻；状态推送到位后清掉。20 秒兜底。
    daemon_pending: Option<(bool, Instant)>,

    scanning: bool,
    scan_finished: bool,
    scan_status: String,
    devices: Vec<ScanDevice>,
    /// 正在识别（还没收到 ProbeDone）的 mac。
    probing: HashSet<String>,

    inputs: BTreeMap<&'static str, Entity<InputState>>,
    demo: bool,
    debug: bool,
    form_error: String,
    current_address: String,
    /// 恢复默认后由 render 在拿到 window 时统一写回表单。
    pending_reload: bool,

    version: String,
    ini_path: String,
    ini_exists: bool,
    daemon_exe: String,
    log_dir: String,
    autostart: bool,
    old_task: bool,

    integrations: Vec<IntegItem>,
    integ_inputs: BTreeMap<String, Entity<InputState>>,

    toasts: Vec<(String, Instant)>,
    _subs: Vec<Subscription>,
}

impl Panel {
    /// 创建面板实体。初始值来自配置快照与共享内存。
    pub fn new(core: Arc<Core>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut inputs = BTreeMap::new();
        for f in &FIELDS_UI {
            if !f.bool_switch {
                let input = cx.new(|cx| InputState::new(window, cx));
                inputs.insert(f.key, input);
            }
        }

        let mut panel = Self {
            core,
            tab: 0,
            reader: shared_mem::Reader::new(),
            status: Status::default(),
            daemon_pending: None,
            scanning: false,
            scan_finished: false,
            scan_status: String::new(),
            devices: Vec::new(),
            probing: HashSet::new(),
            inputs,
            demo: false,
            debug: false,
            form_error: String::new(),
            current_address: String::new(),
            pending_reload: false,
            version: String::new(),
            ini_path: String::new(),
            ini_exists: false,
            daemon_exe: String::new(),
            log_dir: String::new(),
            autostart: false,
            old_task: false,
            integrations: Vec::new(),
            integ_inputs: BTreeMap::new(),
            toasts: Vec::new(),
            _subs: Vec::new(),
        };
        panel.load_integrations(window, cx);
        panel.reload_form(window, cx);
        panel.refresh_status();
        panel
    }

    /// 重新读取状态与元信息。由界面事件循环在收到 `UserEvent::Refresh` 时调用。
    pub fn sync(&mut self, _cx: &mut Context<Self>) {
        self.refresh_status();
        self.autostart = autostart::get().is_some();
        self.old_task = self.core.old_task.load(Ordering::SeqCst);
        if let Some((target, _)) = self.daemon_pending {
            if self.status.daemon == target {
                self.daemon_pending = None;
            }
        }
    }

    /// 周期性杂务：过期 toast、开关 pending 兜底。每 100 ms 调用。
    pub fn tick(&mut self, cx: &mut Context<Self>) {
        let now = Instant::now();
        let before = self.toasts.len();
        self.toasts
            .retain(|(_, at)| now.duration_since(*at) < Duration::from_secs(4));
        let mut changed = before != self.toasts.len();

        if let Some((_, started)) = self.daemon_pending {
            if now.duration_since(started) >= Duration::from_secs(20) {
                self.daemon_pending = None;
                changed = true;
            }
        }
        if changed {
            cx.notify();
        }
    }

    pub fn toast(&mut self, msg: impl Into<String>) {
        self.toasts.push((msg.into(), Instant::now()));
    }

    /// 读互斥体判断 daemon 在不在，再读共享内存算展示值。
    fn refresh_status(&mut self) {
        let daemon = ctl::running();
        if !daemon {
            self.status = Status::default();
            return;
        }
        let now = shared_mem::now_ms();
        let timeout = self.core.timeout_ms.load(Ordering::SeqCst) as u64;
        self.status = match self.reader.read() {
            Some(s) => {
                let bpm = s.effective_bpm(now, timeout);
                let kind = if bpm >= 0 {
                    StatusKind::Ok
                } else {
                    match s.status {
                        shared_mem::HRS_CONNECTING => StatusKind::Connecting,
                        shared_mem::HRS_TIMEOUT => StatusKind::Timeout,
                        _ => StatusKind::NoData,
                    }
                };
                Status {
                    daemon: true,
                    bpm,
                    kind,
                    device: s.device,
                    age_sec: now.saturating_sub(s.tick_ms) / 1000,
                }
            }
            None => Status {
                daemon: true,
                ..Status::default()
            },
        };
    }

    /// 把配置快照写回表单、元信息与超时缓存。
    fn apply_snapshot(
        &mut self,
        snap: &actions::ConfigSnapshot,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for f in &FIELDS_UI {
            let value = snapshot_field(snap, f.key);
            if f.bool_switch {
                if f.key == "demo" {
                    self.demo = value == "1";
                } else {
                    self.debug = value == "1";
                }
            } else if let Some(input) = self.inputs.get(f.key) {
                input.update(cx, |state, cx| state.set_value(value, window, cx));
            }
        }
        self.current_address = snapshot_field(snap, "address");
        self.version = snap.version.to_string();
        self.ini_path = snap.ini_path.clone();
        self.ini_exists = snap.ini_exists;
        self.daemon_exe = snap.daemon_exe.clone();
        self.log_dir = snap.log_dir.clone();
        self.autostart = snap.autostart;
        self.old_task = snap.old_task;
        self.form_error.clear();
        // 快照里的 daemon 状态只用来校准；精确值仍以互斥体探活为准。
        if snap.daemon_running != self.status.daemon {
            self.refresh_status();
        }
    }

    fn reload_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match actions::load_config(&self.core) {
            Ok(snap) => self.apply_snapshot(&snap, window, cx),
            Err(e) => self.toast(format!("读配置失败：{}", e)),
        }
    }

    fn load_integrations(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.integrations.clear();
        self.integ_inputs.clear();
        for item in actions::list_integrations() {
            match item.integration {
                Some(it) => {
                    let input =
                        cx.new(|cx| InputState::new(window, cx).default_value(it.dir.clone()));
                    let file = it.file.clone();
                    let sub = cx.subscribe(&input, move |this, _, ev: &InputEvent, cx| {
                        if matches!(ev, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                            this.save_integration_dir(&file, cx);
                        }
                    });
                    self._subs.push(sub);
                    self.integ_inputs.insert(it.file.clone(), input);
                    self.integrations.push(IntegItem::Ok {
                        file: it.file,
                        name: it.name,
                        steps: it.steps,
                        note: it.note,
                        dir: it.dir,
                        dll_present: item.dll_present,
                    });
                }
                None => self.integrations.push(IntegItem::Err {
                    file: item.file,
                    error: item.error.unwrap_or_default(),
                }),
            }
        }
    }

    fn save_integration_dir(&mut self, file: &str, cx: &mut Context<Self>) {
        let Some(input) = self.integ_inputs.get(file).cloned() else {
            return;
        };
        let value = input.read(cx).value().to_string();
        let current = self.integrations.iter().find_map(|it| match it {
            IntegItem::Ok { file: f, dir, .. } if f == file => Some(dir.clone()),
            _ => None,
        });
        if current.as_deref() == Some(value.as_str()) {
            return;
        }
        match actions::set_integration_dir(file, &value) {
            Ok(()) => {
                if let Some(IntegItem::Ok { dir, .. }) = self
                    .integrations
                    .iter_mut()
                    .find(|it| matches!(it, IntegItem::Ok { file: f, .. } if f == file))
                {
                    *dir = value;
                }
                self.toast("已保存");
            }
            Err(e) => self.toast(format!("保存失败：{}", e)),
        }
        cx.notify();
    }

    // ---------- 动作 ----------

    fn toggle_daemon(&mut self, target: bool, cx: &mut Context<Self>) {
        if self.scanning || self.daemon_pending.is_some() {
            return;
        }
        self.daemon_pending = Some((target, Instant::now()));
        actions::spawn_daemon(
            &self.core,
            if target {
                actions::DaemonAction::Start
            } else {
                actions::DaemonAction::Stop
            },
        );
        cx.notify();
    }

    fn start_scan(&mut self, cx: &mut Context<Self>) {
        if self.scanning || self.core.scan_running.load(Ordering::SeqCst) {
            self.toast("扫描正在进行");
            cx.notify();
            return;
        }
        self.reset_scan_ui();
        self.scanning = true;
        self.scan_status = "准备扫描…".to_string();
        actions::spawn_scan(&self.core, 10);
        cx.notify();
    }

    fn cancel_scan(&mut self, cx: &mut Context<Self>) {
        actions::cancel_scan(&self.core);
        self.scan_status = "取消中…".to_string();
        cx.notify();
    }

    fn discard_scan(&mut self, cx: &mut Context<Self>) {
        actions::spawn_discard_scan(&self.core);
        self.reset_scan_ui();
        self.scan_status = "已放弃，采集已恢复。".to_string();
        cx.notify();
    }

    fn reset_scan_ui(&mut self) {
        self.devices.clear();
        self.scan_status.clear();
        self.scan_finished = false;
        self.scanning = false;
        self.probing.clear();
    }

    fn save_form(&mut self, cx: &mut Context<Self>) -> bool {
        self.form_error.clear();
        let values = self.collect_values(cx);
        match actions::save_config(&self.core, &values) {
            Ok(()) => {
                self.ini_exists = true;
                if let Ok(snap) = actions::load_config(&self.core) {
                    self.current_address = snapshot_field(&snap, "address");
                }
                self.toast("已保存");
                true
            }
            Err(e) => {
                self.form_error = e.clone();
                self.toast(format!("保存失败：{}", e));
                false
            }
        }
    }

    fn collect_values(&self, cx: &Context<Self>) -> Vec<(&'static str, String)> {
        FIELDS_UI
            .iter()
            .map(|f| {
                if f.bool_switch {
                    let on = if f.key == "demo" {
                        self.demo
                    } else {
                        self.debug
                    };
                    (f.key, if on { "1".to_string() } else { "0".to_string() })
                } else {
                    let value = self
                        .inputs
                        .get(f.key)
                        .map(|input| input.read(cx).value().to_string())
                        .unwrap_or_default();
                    (f.key, value)
                }
            })
            .collect()
    }

    fn pick_device(&mut self, mac: String, window: &mut Window, cx: &mut Context<Self>) {
        let entity = cx.entity();
        let core = self.core.clone();
        let desc = format!("把手表设为 {}？\n将保存地址并重启 hr-daemon。", mac);
        let mac0 = mac.clone();
        window.open_alert_dialog(cx, move |alert, _, _| {
            let entity = entity.clone();
            let core = core.clone();
            let mac = mac0.clone();
            let desc = desc.clone();
            alert
                .title("选定手表")
                .description(desc)
                .ok_text("选定")
                .cancel_text("取消")
                .show_cancel(true)
                .on_ok(move |_, _, app| {
                    actions::spawn_apply_address(&core, mac.clone());
                    entity.update(app, |panel, cx| {
                        panel.current_address = mac.clone();
                        panel.ini_exists = true;
                        panel.reset_scan_ui();
                        cx.notify();
                    });
                    true
                })
        });
    }

    fn confirm_reset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let entity = cx.entity();
        let core = self.core.clone();
        window.open_alert_dialog(cx, move |alert, _, _| {
            let entity = entity.clone();
            let core = core.clone();
            alert
                .title("恢复默认")
                .description("恢复默认配置并覆盖 hr-daemon.ini？")
                .ok_text("恢复默认")
                .cancel_text("取消")
                .show_cancel(true)
                .on_ok(move |_, _, app| {
                    match actions::reset_config(&core) {
                        Ok(()) => {
                            entity.update(app, |panel, cx| {
                                panel.pending_reload = true;
                                panel.ini_exists = true;
                                panel.toast("已恢复默认配置，重启 daemon 后生效");
                                cx.notify();
                            });
                        }
                        Err(e) => {
                            entity.update(app, |panel, cx| {
                                panel.toast(format!("失败：{}", e));
                                cx.notify();
                            });
                        }
                    }
                    true
                })
        });
    }

    // ---------- 扫描事件 ----------

    pub fn on_scan_event(&mut self, ev: ScanEvent, cx: &mut Context<Self>) {
        match ev {
            ScanEvent::Stopping => self.scan_status = "正在停止 hr-daemon…".to_string(),
            ScanEvent::Waiting => self.scan_status = "等待手表恢复广播…".to_string(),
            ScanEvent::Device { mac, name } => {
                self.upsert_device(&mac, &name);
                self.scan_status = self.scan_status_text();
            }
            ScanEvent::Probe { mac, name, bpm } => {
                if !self.scanning {
                    return;
                }
                self.probing.insert(mac.clone());
                if let Some(d) = self.devices.iter_mut().find(|d| d.mac == mac) {
                    if !name.is_empty() {
                        d.name = name;
                    }
                    if bpm >= 0 {
                        d.bpm = Some(bpm);
                    }
                }
                self.scan_status = self.scan_status_text();
            }
            ScanEvent::ProbeDone { mac } => {
                if !self.scanning {
                    return;
                }
                self.probing.remove(&mac);
                if let Some(d) = self.devices.iter_mut().find(|d| d.mac == mac) {
                    if d.bpm.is_none() {
                        d.bpm = Some(-1);
                    }
                }
                self.scan_status = self.scan_status_text();
            }
            ScanEvent::Done { count } => {
                // 选表/取消复位后才迟到的过期 done，忽略
                if !self.scanning {
                    return;
                }
                self.scanning = false;
                self.scan_finished = true;
                self.probing.clear();
                self.scan_status = format!("扫描完成，共 {} 台。点一台选定，或点放弃选择。", count);
            }
        }
        cx.notify();
    }

    pub fn on_scan_finished(&mut self, rep: ScanReport, cx: &mut Context<Self>) {
        if rep.cancelled {
            self.reset_scan_ui();
            self.scan_status = "已取消，采集已恢复。".to_string();
        } else if let Some(err) = rep.error {
            self.reset_scan_ui();
            self.toast(format!("扫描启动失败：{}", err));
        } else if self.scan_finished && self.scan_status.is_empty() {
            // Done 事件通常先到；这里用线程终态的计数兜底，避免状态行空着。
            self.scan_status = format!("扫描完成，共 {} 台。点一台选定，或点放弃选择。", rep.count);
        }
        cx.notify();
    }

    fn upsert_device(&mut self, mac: &str, name: &str) {
        if let Some(d) = self
            .devices
            .iter_mut()
            .find(|d| d.mac.eq_ignore_ascii_case(mac))
        {
            if !name.is_empty() {
                d.name = name.to_string();
            }
            return;
        }
        self.devices.push(ScanDevice {
            mac: mac.to_string(),
            name: name.to_string(),
            bpm: None,
        });
    }

    fn scan_status_text(&self) -> String {
        let base = format!("扫描中，已发现 {} 台", self.devices.len());
        if self.probing.is_empty() {
            base
        } else {
            format!("{}，正在识别设备…", base)
        }
    }

    // ---------- 通用组件 ----------

    fn chip(&self, p: &Palette, text: &str, ok: bool) -> AnyElement {
        let (color, border) = if ok {
            (p.ok, with_alpha(p.ok, 0.45))
        } else {
            (p.warn, with_alpha(p.warn, 0.45))
        };
        h_flex()
            .h(px(30.))
            .px(px(14.))
            .rounded(px(8.))
            .border_1()
            .border_color(border)
            .items_center()
            .text_size(px(12.5))
            .font_weight(FontWeight::MEDIUM)
            .text_color(color)
            .child(text.to_string())
            .into_any_element()
    }

    fn card(
        &self,
        p: &Palette,
        title: &str,
        actions: Option<AnyElement>,
        body: AnyElement,
    ) -> AnyElement {
        v_flex()
            .w_full()
            .p(px(16.))
            .rounded(px(12.))
            .bg(p.surfaceContainerLow)
            .shadow_sm()
            .child(
                h_flex()
                    .w_full()
                    .gap(px(8.))
                    .mb(px(12.))
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(15.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.onSurface)
                            .child(title.to_string()),
                    )
                    .when_some(actions, |this, actions| this.child(actions)),
            )
            .child(body)
            .into_any_element()
    }

    fn banner(&self, p: &Palette, parts: Vec<AnyElement>) -> AnyElement {
        h_flex()
            .w_full()
            .flex_wrap()
            .items_center()
            .rounded(px(12.))
            .bg(p.tertiaryContainer)
            .text_color(p.onTertiaryContainer)
            .px(px(16.))
            .py(px(12.))
            .text_size(px(12.5))
            .children(parts)
            .into_any_element()
    }

    fn text_button(
        &self,
        id: impl Into<ElementId>,
        label: &str,
        cx: &mut Context<Self>,
        on_click: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) -> AnyElement {
        Button::new(id)
            .text()
            .small()
            .label(label.to_string())
            .on_click(cx.listener(move |this, _, _, cx| on_click(this, cx)))
            .into_any_element()
    }

    // ---------- 顶栏 ----------

    fn header(&mut self, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let running = self.status.daemon;
        let checked = self
            .daemon_pending
            .map(|(target, _)| target)
            .unwrap_or(running);

        h_flex()
            .w_full()
            .gap(px(10.))
            .px(px(18.))
            .pt(px(12.))
            .pb(px(10.))
            // gpui 的 svg 只在设了 text_color 时才绘制（它按 alpha 掩模上色），
            // 少了颜色整块图标就是空白，不是尺寸问题。
            .child(svg().data(HEART_SVG).size(px(26.)).flex_none().text_color(p.primary))
            .child(
                div()
                    .flex_1()
                    .text_size(px(22.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.onSurface)
                    .child("BLE 心率"),
            )
            .child(self.chip(p, if running { "运行中" } else { "未运行" }, running))
            .child(
                div()
                    .text_size(px(12.5))
                    .text_color(p.onSurfaceVariant)
                    .child("hr-daemon"),
            )
            .child(
                Switch::new("daemon")
                    .checked(checked)
                    .disabled(self.scanning)
                    .accessibility_label("启动或停止 hr-daemon")
                    .on_click(cx.listener(|this, target, _, cx| {
                        this.toggle_daemon(*target, cx);
                    })),
            )
            .into_any_element()
    }

    // ---------- 标签一：心率与连接 ----------

    fn tab_heart(&mut self, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let body = self.status_card_body(p);
        let restart = self.text_button("btn-restart", "重启", cx, |this, _cx| {
            actions::spawn_daemon(&this.core, actions::DaemonAction::Restart);
        });
        let logs = Button::new("btn-logs")
            .text()
            .small()
            .label("打开日志")
            .tooltip(format!("打开 {}", self.log_dir))
            .on_click(cx.listener(|this, _, _, cx| {
                if let Err(e) = actions::open_logs() {
                    this.toast(e);
                    cx.notify();
                }
            }))
            .into_any_element();
        let status_actions = h_flex()
            .gap(px(8.))
            .child(restart)
            .child(logs)
            .into_any_element();

        let scan_body = self.scan_card_body(p, cx);
        let mut col = v_flex().w_full().gap(px(14.));
        if !self.status.daemon {
            col = col.child(self.banner(
                p,
                vec![div().child("hr-daemon 未运行。用右上角开关启动。").into_any_element()],
            ));
        }
        col.child(self.card(p, "实时状态", Some(status_actions), body))
            .child(self.card(p, "选择手表", None, scan_body))
            .into_any_element()
    }

    fn status_card_body(&self, p: &Palette) -> AnyElement {
        let live = self.status.bpm >= 0;
        let bpm_text = if live {
            self.status.bpm.to_string()
        } else {
            "--".to_string()
        };
        let bpm_color = if live { p.primary } else { p.onSurfaceVariant };

        let mut sub = h_flex()
            .flex_wrap()
            .items_center()
            .text_size(px(13.))
            .text_color(p.onSurfaceVariant);
        if !self.status.device.is_empty() {
            sub = sub
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.onSurface)
                        .child(self.status.device.clone()),
                )
                .child(div().child(" · "));
        }
        sub = sub.child(div().child(self.status.kind.text()));
        if self.status.age_sec > 3 && live {
            sub = sub.child(div().child(format!(" · {} 秒前更新", self.status.age_sec)));
        }

        v_flex()
            .w_full()
            .gap(px(4.))
            .child(
                h_flex()
                    .items_end()
                    .gap(px(6.))
                    .child(
                        div()
                            .text_size(px(58.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .line_height(px(61.))
                            .text_color(bpm_color)
                            .child(bpm_text),
                    )
                    .when(live, |this| {
                        this.child(
                            div()
                                .pb(px(8.))
                                .text_size(px(16.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(bpm_color)
                                .child("bpm"),
                        )
                    }),
            )
            .child(sub)
            .into_any_element()
    }

    fn scan_card_body(&mut self, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let hint = h_flex()
            .w_full()
            .flex_wrap()
            .items_center()
            .mb(px(12.))
            .text_size(px(12.5))
            .text_color(p.onSurfaceVariant)
            .child(div().child("手表打开"))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.onSurface)
                    .child("心率广播"),
            )
            .child(div().child("页面并保持亮屏。扫描会先停止 daemon，选定手表后自动恢复。"));

        let mut buttons = h_flex().gap(px(8.)).child(
            Button::new("btn-scan")
                .primary()
                .label("扫描 10 秒")
                .disabled(self.scanning)
                .on_click(cx.listener(|this, _, _, cx| this.start_scan(cx))),
        );
        if self.scanning {
            buttons = buttons.child(
                Button::new("btn-scan-cancel")
                    .text()
                    .small()
                    .label("取消")
                    .on_click(cx.listener(|this, _, _, cx| this.cancel_scan(cx))),
            );
        }
        if self.scan_finished {
            buttons = buttons.child(
                Button::new("btn-scan-discard")
                    .text()
                    .small()
                    .label("放弃选择")
                    .on_click(cx.listener(|this, _, _, cx| this.discard_scan(cx))),
            );
        }

        let n = self.devices.len();
        let rows: Vec<AnyElement> = (0..n).map(|ix| self.device_row(ix, p, cx)).collect();

        let mut body = v_flex()
            .w_full()
            .child(hint)
            .child(buttons)
            .when(self.scanning, |this| {
                this.child(
                    v_flex()
                        .w_full()
                        .mt(px(12.))
                        .child(Progress::new("scan").loading(true)),
                )
            })
            .child(
                div()
                    .w_full()
                    .mt(px(10.))
                    .min_h(px(18.))
                    .text_size(px(12.5))
                    .text_color(p.warn)
                    .child(self.scan_status.clone()),
            );
        if !rows.is_empty() {
            body = body.child(v_flex().w_full().mt(px(12.)).gap(px(6.)).children(rows));
        }
        body.into_any_element()
    }

    fn device_row(&mut self, ix: usize, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let d = self.devices[ix].clone();
        let is_current =
            !self.current_address.is_empty() && d.mac.eq_ignore_ascii_case(&self.current_address);
        let main = if d.name.is_empty() {
            d.mac.clone()
        } else {
            d.name.clone()
        };
        let sub = if d.name.is_empty() {
            format!("{} · 未命名", d.mac)
        } else {
            d.mac.clone()
        };

        let fg = if is_current {
            p.onPrimaryContainer
        } else {
            p.onSurface
        };
        let sub_fg = if is_current {
            p.onPrimaryContainer
        } else {
            p.onSurfaceVariant
        };
        let bg = if is_current {
            p.primaryContainer
        } else {
            p.surfaceContainerHigh
        };
        let hover = if is_current {
            p.primaryContainer
        } else {
            blend(p.surfaceContainerHigh, p.primary, 0.06)
        };

        let mut row = h_flex()
            .id(("dev", ix))
            .w_full()
            .gap(px(10.))
            .items_center()
            .px(px(18.))
            .py(px(9.))
            .rounded(px(24.))
            .bg(bg)
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(1.))
                    .child(
                        div()
                            .text_size(px(13.5))
                            .font_weight(if is_current {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::MEDIUM
                            })
                            .text_color(fg)
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(main),
                    )
                    .child(
                        div()
                            .font_family("Consolas")
                            .text_size(px(11.5))
                            .text_color(sub_fg)
                            .child(sub),
                    ),
            );

        if let Some(bpm) = d.bpm {
            if bpm >= 0 {
                row = row.child(
                    div()
                        .px(px(10.))
                        .py(px(3.))
                        .rounded(px(999.))
                        .bg(p.tertiaryContainer)
                        .text_size(px(11.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(if is_current {
                            p.onPrimaryContainer
                        } else {
                            p.onTertiaryContainer
                        })
                        .child(format!("{} bpm", bpm)),
                );
            } else {
                row = row.child(
                    div()
                        .px(px(10.))
                        .py(px(3.))
                        .rounded(px(999.))
                        .border_1()
                        .border_color(p.outlineVariant)
                        .text_size(px(11.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.outline)
                        .child("无心率"),
                );
            }
        }

        if is_current {
            row = row.child(
                div()
                    .text_size(px(11.))
                    .text_color(p.onPrimaryContainer)
                    .child("当前"),
            );
        }

        let mac = d.mac.clone();
        row.on_click(cx.listener(move |this, _, window, cx| {
            this.pick_device(mac.clone(), window, cx);
        }))
        .into_any_element()
    }

    // ---------- 标签二：配置 ----------

    fn tab_config(&mut self, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let mut fields = v_flex().w_full().gap(px(14.));
        for f in &FIELDS_UI {
            fields = fields.child(self.field_row(f, p, cx));
        }
        let mut body = fields;
        if !self.form_error.is_empty() {
            body = body.child(
                div()
                    .mt(px(4.))
                    .text_size(px(12.))
                    .text_color(p.error)
                    .child(self.form_error.clone()),
            );
        }

        let save = Button::new("btn-save")
            .secondary()
            .label("保存")
            .on_click(cx.listener(|this, _, _, cx| {
                this.save_form(cx);
                cx.notify();
            }));
        let save_restart = Button::new("btn-save-restart")
            .primary()
            .label("保存并重启 daemon")
            .on_click(cx.listener(|this, _, _, cx| {
                if this.save_form(cx) {
                    actions::spawn_daemon(&this.core, actions::DaemonAction::Restart);
                }
                cx.notify();
            }));
        let reset = Button::new("btn-reset")
            .outline()
            .custom(
                ButtonCustomVariant::new(cx)
                    .color(p.outline.into())
                    .foreground(p.error.into())
                    .hover_foreground(p.error.into()),
            )
            .label("恢复默认")
            .on_click(cx.listener(|this, _, window, cx| this.confirm_reset(window, cx)));
        body = body.child(
            h_flex()
                .w_full()
                .gap(px(8.))
                .mt(px(14.))
                .child(save)
                .child(save_restart)
                .child(reset),
        );

        let config_card = self.card(p, "配置", None, body.into_any_element());

        // 高级卡片
        let mut adv = v_flex().w_full().gap(px(14.));
        if self.old_task {
            adv = adv.child(self.banner(
                p,
                vec![
                        div()
                            .child(
                                "检测到旧版计划任务 HuaweiHRDaemon，开机时会直接启动 daemon。运行 ",
                            )
                            .into_any_element(),
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("scripts\\uninstall-task.ps1")
                            .into_any_element(),
                        div().child(" 删除它，改用开机自启。").into_any_element(),
                    ],
            ));
        }
        adv = adv.child(
            h_flex()
                .w_full()
                .justify_between()
                .items_center()
                .gap(px(16.))
                .child(
                    v_flex()
                        .flex_1()
                        .child(
                            div()
                                .text_size(px(14.))
                                .text_color(p.onSurface)
                                .child("开机自启"),
                        )
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(p.onSurfaceVariant)
                                .child("登录后只在托盘运行，不弹面板"),
                        ),
                )
                .child(
                    Switch::new("autostart")
                        .checked(self.autostart)
                        .accessibility_label("开机自启")
                        .on_click(cx.listener(|this, checked, _, cx| {
                            match actions::set_autostart(*checked) {
                                Ok(()) => this.autostart = *checked,
                                Err(e) => this.toast(format!("失败：{}", e)),
                            }
                            cx.notify();
                        })),
                ),
        );
        let advanced = self.card(p, "高级", None, adv.into_any_element());

        v_flex()
            .w_full()
            .gap(px(14.))
            .child(config_card)
            .child(advanced)
            .into_any_element()
    }

    fn field_row(&mut self, f: &FieldUi, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        if f.bool_switch {
            let checked = if f.key == "demo" {
                self.demo
            } else {
                self.debug
            };
            let key = f.key;
            return h_flex()
                .w_full()
                .justify_between()
                .items_center()
                .gap(px(16.))
                .child(
                    v_flex()
                        .flex_1()
                        .child(
                            div()
                                .text_size(px(14.))
                                .text_color(p.onSurface)
                                .child(f.desc),
                        )
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(p.onSurfaceVariant)
                                .child(f.sub),
                        ),
                )
                .child(Switch::new(key).checked(checked).on_click(cx.listener(
                    move |this, checked, _, cx| {
                        if key == "demo" {
                            this.demo = *checked;
                        } else {
                            this.debug = *checked;
                        }
                        cx.notify();
                    },
                )))
                .into_any_element();
        }

        let input = self.inputs.get(f.key).cloned();
        let mut row = v_flex().w_full().gap(px(6.)).child(
            div()
                .text_size(px(12.5))
                .text_color(p.onSurfaceVariant)
                .child(f.desc),
        );
        if let Some(input) = input {
            row = row.child(div().w_full().child(Input::new(&input)));
        }
        row.child(
            div()
                .text_size(px(12.))
                .text_color(p.onSurfaceVariant)
                .child(f.sub),
        )
        .into_any_element()
    }

    // ---------- 标签三：插件 ----------

    fn tab_plugins(&mut self, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let open = Button::new("btn-open-plugins")
            .text()
            .small()
            .label("打开 plugins 目录")
            .on_click(cx.listener(|this, _, _, cx| {
                if let Err(e) = actions::open_plugins_dir() {
                    this.toast(e);
                    cx.notify();
                }
            }))
            .into_any_element();

        let mut list = v_flex().w_full().gap(px(12.)).child(
            div()
                .text_size(px(12.5))
                .text_color(p.onSurfaceVariant)
                .child("插件在本程序的 plugins 目录，复制 DLL 到宿主的插件目录后重启宿主。"),
        );
        for ix in 0..self.integrations.len() {
            list = list.child(self.integ_block(ix, p, cx));
        }

        self.card(p, "第三方程序接入", Some(open), list.into_any_element())
    }

    fn integ_block(&mut self, ix: usize, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let item = self.integrations[ix].clone();
        match item {
            IntegItem::Err { file, error } => v_flex()
                .w_full()
                .p(px(16.))
                .rounded(px(12.))
                .bg(p.surfaceContainer)
                .child(
                    div()
                        .text_size(px(15.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.onSurface)
                        .child(file),
                )
                .child(
                    div()
                        .mt(px(8.))
                        .text_size(px(12.))
                        .text_color(p.error)
                        .child(format!("解析失败：{}", error)),
                )
                .into_any_element(),
            IntegItem::Ok {
                file,
                name,
                steps,
                note,
                dir,
                dll_present,
            } => {
                let input = self.integ_inputs.get(&file).cloned();
                let steps_el =
                    v_flex()
                        .w_full()
                        .gap(px(3.))
                        .children(steps.iter().enumerate().map(|(n, step)| {
                            h_flex()
                                .items_start()
                                .child(
                                    div()
                                        .w(px(18.))
                                        .text_size(px(12.5))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(p.primary)
                                        .child(format!("{}.", n + 1)),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .text_size(px(12.5))
                                        .text_color(p.onSurfaceVariant)
                                        .child(step.clone()),
                                )
                        }));

                let file_open = file.clone();
                let open_host = Button::new(("open-host", ix))
                    .text()
                    .small()
                    .label(format!("打开 {} 插件目录", name))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Err(e) = actions::open_host_dir(&file_open) {
                            this.toast(e);
                            cx.notify();
                        }
                    }));

                let mut block = v_flex()
                    .w_full()
                    .p(px(16.))
                    .rounded(px(12.))
                    .bg(p.surfaceContainer)
                    .child(
                        h_flex()
                            .w_full()
                            .gap(px(10.))
                            .mb(px(10.))
                            .items_center()
                            .child(
                                div()
                                    .flex_1()
                                    .text_size(px(15.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.onSurface)
                                    .child(name),
                            )
                            .child(self.chip(
                                p,
                                if dll_present {
                                    "DLL 就绪"
                                } else {
                                    "DLL 缺失"
                                },
                                dll_present,
                            )),
                    );
                if !steps.is_empty() {
                    block = block.child(steps_el).child(div().h(px(6.)));
                }
                if let Some(input) = input {
                    block = block
                        .child(
                            v_flex()
                                .w_full()
                                .mt(px(14.))
                                .child(div().w_full().child(Input::new(&input))),
                        )
                        .child(
                            div()
                                .mt(px(4.))
                                .text_size(px(12.))
                                .text_color(p.onSurfaceVariant)
                                .child("留空自动探测"),
                        );
                }
                block = block.child(h_flex().mt(px(12.)).child(open_host));
                if !note.is_empty() {
                    block = block.child(
                        div()
                            .mt(px(12.))
                            .pt(px(10.))
                            .border_t_1()
                            .border_color(p.outlineVariant)
                            .text_size(px(11.5))
                            .text_color(p.outline)
                            .child(note),
                    );
                }
                let _ = dir;
                block.into_any_element()
            }
        }
    }

    // ---------- 页脚与 toast ----------

    fn footer(&self, p: &Palette) -> AnyElement {
        let mut line = format!("hr-manager v{} · 配置 {}", self.version, self.ini_path);
        if !self.ini_exists {
            line.push_str("，使用默认值");
        }
        line.push_str(&format!(" · daemon {}", self.daemon_exe));
        div()
            .w_full()
            .mt(px(8.))
            .text_size(px(11.))
            .text_color(p.outline)
            .text_center()
            .child(line)
            .into_any_element()
    }

    fn toast_stack(&self, p: &Palette) -> AnyElement {
        v_flex()
            .absolute()
            .left(px(16.))
            .bottom(px(16.))
            .gap(px(8.))
            .w(px(360.))
            .children(self.toasts.iter().map(|(text, _)| {
                div()
                    .px(px(16.))
                    .py(px(12.))
                    .rounded(px(4.))
                    .bg(p.inverseSurface)
                    .text_color(p.inverseOnSurface)
                    .text_size(px(13.5))
                    .child(text.clone())
                    .into_any_element()
            }))
            .into_any_element()
    }
}

impl Render for Panel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.pending_reload {
            self.pending_reload = false;
            self.reload_form(window, cx);
        }

        let p = Palette::DARK;
        let tab = self.tab;
        let body: AnyElement = match tab {
            0 => self.tab_heart(&p, cx),
            1 => self.tab_config(&p, cx),
            _ => self.tab_plugins(&p, cx),
        };

        v_flex()
            .relative()
            .size_full()
            .bg(p.background)
            .text_color(p.onSurface)
            .text_size(px(14.))
            .child(self.header(&p, cx))
            .child(
                div()
                    .w_full()
                    .px(px(12.))
                    .border_b_1()
                    .border_color(p.outlineVariant)
                    .child(
                        TabBar::new("tabs")
                            .underline()
                            .selected_index(tab)
                            .on_click(cx.listener(|this, ix, _, cx| {
                                this.tab = *ix;
                                cx.notify();
                            }))
                            .child(Tab::new().label("心率与连接"))
                            .child(Tab::new().label("配置"))
                            .child(Tab::new().label("插件")),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .w_full()
                    .pt(px(20.))
                    .px(px(24.))
                    .pb(px(32.))
                    .overflow_y_scrollbar()
                    .child(
                        v_flex()
                            .w_full()
                            .max_w(px(820.))
                            .mx_auto()
                            .child(body)
                            .child(self.footer(&p)),
                    ),
            )
            .child(self.toast_stack(&p))
    }
}

/// 从快照里按 key 取原始值。
fn snapshot_field(snap: &actions::ConfigSnapshot, key: &str) -> String {
    snap.fields
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, v)| v.clone())
        .unwrap_or_default()
}

fn with_alpha(color: Rgba, a: f32) -> Hsla {
    let mut c: Hsla = color.into();
    c.a = a;
    c
}

/// 在 sRGB 上按 alpha 混一个颜色，给设备行的 hover 叠色用。
fn blend(base: Rgba, over: Rgba, a: f32) -> Rgba {
    Rgba {
        r: base.r * (1.0 - a) + over.r * a,
        g: base.g * (1.0 - a) + over.g * a,
        b: base.b * (1.0 - a) + over.b * a,
        a: 1.0,
    }
}

/// 把全局 gpui-kit 主题切到暗色，并套上 MD3 令牌。
pub fn apply_theme(cx: &mut App) {
    let families: Vec<String> = cx
        .text_system()
        .all_font_names()
        .iter()
        .map(|f| f.to_string())
        .collect();
    let font = ["Microsoft YaHei UI", "Noto Sans CJK SC", "Microsoft YaHei"]
        .iter()
        .find(|c| families.iter().any(|f| f == *c))
        .map(|s| s.to_string());

    Theme::change(ThemeMode::Dark, None, cx);
    Theme::update(cx, |theme| {
        if let Some(font) = &font {
            theme.font_family = font.clone().into();
        }
        theme.font_size = px(14.);
        theme.radius = px(8.);
        theme.radius_lg = px(14.);
        theme::apply(&mut theme.colors, &Palette::DARK);
    });
}
