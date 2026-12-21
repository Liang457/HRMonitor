// src/tray.rs —— 托盘图标 + 菜单。
//
// 托盘是 manager 常驻的全部可见物（面板关掉时它还在）。图标是代码现画的红心，
// 不往仓库塞资源文件。tray-icon 的事件回调要求 `Send + 'static`，而 gpui 的
// 界面上下文不是 `Send`，所以回调只把 `UserEvent` 塞进通道，由界面事件循环
// 取出后更新面板或执行动作。
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

use crate::autostart;
use crate::state::UserEvent;

pub const ID_OPEN: &str = "open";
pub const ID_RESTART: &str = "restart";
pub const ID_AUTOSTART: &str = "autostart";
pub const ID_QUIT: &str = "quit";

/// 托盘句柄。`_icon` 必须与 `Tray` 同寿命：句柄一旦释放，图标随即消失。
pub struct Tray {
    _icon: TrayIcon,
    autostart: Mutex<bool>,
}

/// 创建托盘图标与初始菜单。菜单与图标的回调把事件写入 `tx`。
pub fn build(tx: Sender<UserEvent>) -> Result<Tray, String> {
    let enabled = autostart::get().is_some();
    let menu = build_menu(enabled);
    let icon = TrayIconBuilder::new()
        .with_tooltip(concat!(
            "BLE 心率 —— hr-manager v",
            env!("CARGO_PKG_VERSION")
        ))
        .with_icon(heart_icon()?)
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .build()
        .map_err(|e| format!("创建托盘失败：{}", e))?;

    let tx_menu = tx.clone();
    // tray-icon 0.28（经 muda 0.22）起回调类型是 Option<Arc<dyn Fn(MenuEvent) + Send + Sync>>
    MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
        let id = event.id().0.clone();
        if let Some(ue) = menu_event(&id) {
            let _ = tx_menu.send(ue);
        }
    })));
    let tx_icon = tx;
    tray_icon::TrayIconEvent::set_event_handler(Some(move |event: tray_icon::TrayIconEvent| {
        use tray_icon::{MouseButton, MouseButtonState};
        if let tray_icon::TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            ..
        } = event
        {
            let _ = tx_icon.send(UserEvent::OpenPanel);
        }
    }));

    Ok(Tray {
        _icon: icon,
        autostart: Mutex::new(enabled),
    })
}

fn build_menu(autostart: bool) -> Menu {
    let menu = Menu::new();
    let _ = menu.append(&MenuItem::with_id(ID_OPEN, "打开面板", true, None));
    let _ = menu.append(&MenuItem::with_id(ID_RESTART, "重启采集", true, None));
    let _ = menu.append(&CheckMenuItem::with_id(
        ID_AUTOSTART,
        "开机自启",
        true,
        autostart,
        None,
    ));
    let _ = menu.append(&PredefinedMenuItem::separator());
    let _ = menu.append(&MenuItem::with_id(ID_QUIT, "退出", true, None));
    menu
}

impl Tray {
    /// 同步「开机自启」勾选状态。特征值没变时不重建菜单，避免菜单闪烁。
    pub fn sync_autostart(&self, enabled: bool) {
        let mut last = self.autostart.lock().unwrap();
        if *last != enabled {
            *last = enabled;
            self._icon.set_menu(Some(Box::new(build_menu(enabled))));
        }
    }
}

/// 把菜单项 ID 翻译成用户事件。
fn menu_event(id: &str) -> Option<UserEvent> {
    Some(match id {
        ID_OPEN => UserEvent::OpenPanel,
        ID_RESTART => UserEvent::RestartDaemon,
        ID_AUTOSTART => UserEvent::ToggleAutostart,
        ID_QUIT => UserEvent::Quit,
        _ => return None,
    })
}

/// 用代码画一颗 32×32 红心当托盘图标。
fn heart_icon() -> Result<Icon, String> {
    const S: usize = 32;
    let mut rgba = vec![0u8; S * S * 4];
    for y in 0..S {
        for x in 0..S {
            // 隐式心形：(x² + y² - 1)³ - x²·y³ < 0，坐标归一到 [-1, 1] 附近
            let u = (x as f32 - 15.5) / 12.5;
            let v = (16.5 - y as f32) / 12.5;
            let a = u * u + v * v - 1.0;
            if a * a * a - u * u * v * v * v < 0.0 {
                let i = (y * S + x) * 4;
                rgba[i] = 235;
                rgba[i + 1] = 64;
                rgba[i + 2] = 92;
                rgba[i + 3] = 255;
            }
        }
    }
    Icon::from_rgba(rgba, S as u32, S as u32).map_err(|e| format!("生成图标失败：{}", e))
}
