//! 自绘 WinUI ToggleSwitch。
//!
//! 组件库的 `Switch` 几何不可调，而 WinUI 的开关是 40 × 20 的轨道加 12 px
//! 滑块，只能自己画。契约：`FluentToggle::new(id).checked(bool).on_change(..)`。

use std::rc::Rc;
use std::time::Duration;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::ui::tokens::Palette;

/// 轨道尺寸。
const TRACK_WIDTH: f32 = 40.0;
const TRACK_HEIGHT: f32 = 20.0;
/// 滑块直径与圆心到两端的距离。
const THUMB: f32 = 12.0;
const THUMB_INSET: f32 = 10.0;
/// 悬停时滑块放大的直径。
const THUMB_HOVER: f32 = 14.0;
/// 圆心定位盒尺寸，取悬停直径，保证放大时圆心不动。
const THUMB_BOX: f32 = THUMB_HOVER;

/// 一个 WinUI 风格的开关。
#[derive(IntoElement)]
pub struct FluentToggle {
    id: ElementId,
    checked: bool,
    disabled: bool,
    on_change: Option<Rc<dyn Fn(&bool, &mut Window, &mut App)>>,
}

impl FluentToggle {
    /// 新建开关，默认关闭。
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            checked: false,
            disabled: false,
            on_change: None,
        }
    }

    /// 设置当前状态。
    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    /// 禁用：不响应点击，整体 0.4 不透明度。
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// 状态要变化时的回调；是否真正切换由调用方决定。
    pub fn on_change<F>(mut self, handler: F) -> Self
    where
        F: Fn(&bool, &mut Window, &mut App) + 'static,
    {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for FluentToggle {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = Palette::current(cx);
        let checked = self.checked;
        let disabled = self.disabled;
        let id = self.id;

        let group: SharedString = format!("toggle-{:?}", id).into();
        let track_background: Hsla = if checked {
            p.accent.into()
        } else {
            transparent_black()
        };
        let track_hover: Hsla = if checked {
            p.accent.into()
        } else {
            p.subtle_hover.into()
        };
        let track_pressed: Hsla = if checked {
            p.accent.into()
        } else {
            p.subtle_pressed.into()
        };
        let thumb_color = if checked {
            p.on_accent
        } else {
            p.ink_secondary
        };
        let stroke_strong: Hsla = p.stroke_strong.into();

        // 关闭态圆心的 x 是 10，开启态是 40 - 10 = 30；定位盒宽 14，
        // 左上角因此分别是 3 和 23。切换时 id 变化，动画从起点重新跑。
        let (from, to) = if checked {
            (
                THUMB_INSET - THUMB_BOX / 2.0,
                TRACK_WIDTH - THUMB_INSET - THUMB_BOX / 2.0,
            )
        } else {
            (
                TRACK_WIDTH - THUMB_INSET - THUMB_BOX / 2.0,
                THUMB_INSET - THUMB_BOX / 2.0,
            )
        };
        let animation_id: ElementId =
            format!("thumb-{:?}-{}", id, if checked { 1 } else { 0 }).into();
        let animation = Animation::new(Duration::from_millis(150))
            .with_easing(gpui_kit::base::animation::cubic_bezier(0.1, 0.9, 0.2, 1.0));

        let thumb = div()
            .absolute()
            .top(px((TRACK_HEIGHT - THUMB_BOX) / 2.0))
            .size(px(THUMB_BOX))
            .flex()
            .items_center()
            .justify_center()
            .with_animation(animation_id, animation, move |thumb, progress| {
                thumb.left(px(from + (to - from) * progress))
            })
            .child(
                div()
                    .size(px(THUMB))
                    .rounded_full()
                    .bg(thumb_color)
                    .group_hover(group.clone(), |style| style.size(px(THUMB_HOVER))),
            );

        let on_change = self.on_change;
        let toggle = div()
            .id(id)
            .relative()
            .w(px(TRACK_WIDTH))
            .h(px(TRACK_HEIGHT))
            .flex_shrink_0()
            .rounded(px(TRACK_HEIGHT / 2.0))
            .bg(track_background)
            .hover(move |style| style.bg(track_hover))
            .active(move |style| style.bg(track_pressed))
            .group(group)
            .opacity(if disabled { 0.4 } else { 1.0 })
            // 关闭态描边画成一层覆盖物，滑块定位就不受 1px 边框影响；
            // 开启态按 WinUI 无描边，直接不画这一层。
            .when(!checked, |toggle| {
                toggle.child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(px(TRACK_HEIGHT / 2.0))
                        .border_1()
                        .border_color(stroke_strong),
                )
            })
            .when(!disabled, move |toggle| {
                let on_change = on_change.clone();
                toggle.cursor_pointer().on_click(move |_, window, cx| {
                    if let Some(handler) = on_change.as_ref() {
                        handler(&!checked, window, cx);
                    }
                })
            })
            .child(thumb);

        toggle
    }
}
