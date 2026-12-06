//! 自绘标题行：左侧品牌，右侧 Windows 原生 caption 命中区。
//!
//! 最小化、最大化/还原、关闭都挂在 `window_control_area` 上，由窗口系统自己
//! 处理点击、双击最大化与贴靠布局；这里只负责画图标和悬停底色。

use gpui_kit::component::{h_flex, ActiveTheme as _, Icon, IconName};
use gpui_kit::*;

use crate::ui::tokens::{Palette, SMALL_SIZE};

/// 标题行左侧的心形图标。gpui 把 SVG 当 alpha 掩模上色，fill 只需不透明。
const HEART_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><path fill="#FFFFFF" d="M16 29C9 23 2 17.5 2 10.8 2 6 5.6 3 9.6 3c2.6 0 5 1.3 6.4 3.6C17.4 4.3 19.8 3 22.4 3 26.4 3 30 6 30 10.8c0 6.7-7 12.2-14 18.2z"/></svg>"##;

/// 标题行高度。
const HEIGHT: f32 = 32.0;
/// caption 按钮尺寸，与 Windows 自己的一致。
const BUTTON_WIDTH: f32 = 46.0;

/// 画标题行。
pub fn title_row(p: &Palette, window: &Window, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let close_hover = theme.danger_hover;
    let close_foreground = theme.danger_foreground;

    let mut caption = h_flex().h_full().flex_shrink_0();
    caption = caption
        .child(caption_button(
            "caption-min",
            WindowControlArea::Min,
            IconName::WindowMinimize,
            p.ink,
            p.subtle_hover.into(),
            p.ink.into(),
        ))
        .child(if window.is_maximized() {
            caption_button(
                "caption-restore",
                WindowControlArea::Max,
                IconName::WindowRestore,
                p.ink,
                p.subtle_hover.into(),
                p.ink.into(),
            )
        } else {
            caption_button(
                "caption-max",
                WindowControlArea::Max,
                IconName::WindowMaximize,
                p.ink,
                p.subtle_hover.into(),
                p.ink.into(),
            )
        })
        .child(caption_button(
            "caption-close",
            WindowControlArea::Close,
            IconName::WindowClose,
            p.ink,
            close_hover,
            close_foreground,
        ));

    h_flex()
        .h(px(HEIGHT))
        .w_full()
        .flex_shrink_0()
        .border_b_1()
        .border_color(p.divider)
        .child(
            h_flex()
                .h_full()
                .flex_1()
                .min_w(px(0.0))
                .items_center()
                .gap(px(8.0))
                .pl(px(16.0))
                .window_control_area(WindowControlArea::Drag)
                .child(
                    svg()
                        .data(HEART_SVG)
                        .size(px(16.0))
                        .flex_none()
                        .text_color(p.accent),
                )
                .child(
                    div()
                        .text_size(px(SMALL_SIZE))
                        .text_color(p.ink_secondary)
                        .child("BLE 心率"),
                ),
        )
        .child(caption)
        .into_any_element()
}

fn caption_button(
    id: &'static str,
    area: WindowControlArea,
    icon: IconName,
    foreground: Rgba,
    hover_background: Hsla,
    hover_foreground: Hsla,
) -> AnyElement {
    let foreground: Hsla = foreground.into();
    div()
        .id(id)
        .w(px(BUTTON_WIDTH))
        .h(px(HEIGHT))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .text_color(foreground)
        .hover(move |style| style.bg(hover_background).text_color(hover_foreground))
        .active(move |style| style.bg(hover_background).text_color(hover_foreground))
        .window_control_area(area)
        .child(Icon::new(icon).size(px(10.0)))
        .into_any_element()
}
