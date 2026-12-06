//! 把 MD3 配色令牌映射到 gpui-kit 的语义 token。
//!
//! 目标是与原面板同一套观感：卡片用 surface-container-low，设备行用
//! surface-container-high，主色为浅粉种子导出的 primary。dark.css 的导出只带
//! 核心角色，缺少 M3 的 `*-fixed` 变体；用到它们的语义项就近取同族主角色，
//! 不另造数值。表格/侧栏/图表等面板没用到的 token 也一并落位，保证整套调色板
//! 都有明确归属。

use gpui_kit::component::theme::ThemeColor;
use gpui_kit::Hsla;
use gpui_kit::Rgba;

use crate::ui::palette::Palette;

fn h(c: Rgba) -> Hsla {
    c.into()
}

fn alpha(c: Rgba, a: f32) -> Hsla {
    let mut s: Hsla = c.into();
    s.a = a;
    s
}

/// 按 MD3 角色重设整套 token。
pub fn apply(colors: &mut ThemeColor, p: &Palette) {
    colors.background = h(p.background);
    colors.foreground = h(p.onBackground);
    colors.border = h(p.outlineVariant);
    colors.muted = h(p.surfaceContainerLow);
    colors.muted_foreground = h(p.onSurfaceVariant);
    colors.primary = h(p.primary);
    colors.primary_foreground = h(p.onPrimary);
    colors.primary_hover = h(p.primaryContainer);
    colors.primary_active = h(p.primary);
    colors.secondary = h(p.secondary);
    colors.secondary_foreground = h(p.onSecondary);
    colors.secondary_hover = h(p.secondaryContainer);
    colors.secondary_active = h(p.secondary);
    colors.accent = h(p.surfaceTint);
    colors.accent_foreground = h(p.onPrimary);
    // 输入框底用最高一档容器色，才压得住卡片的 surfaceContainerLow。
    colors.input = h(p.surfaceContainerHighest);
    colors.caret = h(p.primary);
    colors.ring = h(p.primary);
    colors.selection = alpha(p.primary, 0.22);
    // 开关关掉时必须与打开时不同色：gpui-kit 的开关用 switch 画轨道底、
    // primary 画选中轨道，两处都给 primary 会让关着的开关看着像打开。
    colors.switch = h(p.surfaceContainerHighest);
    colors.switch_thumb = h(p.onPrimary);
    colors.slider_bar = h(p.primary);
    colors.slider_thumb = h(p.primary);
    colors.progress_bar = h(p.primary);
    colors.scrollbar = h(p.surfaceContainerLow);
    colors.scrollbar_thumb = h(p.surfaceContainerHighest);
    colors.scrollbar_thumb_hover = h(p.outlineVariant);
    colors.tab_bar = h(p.surface);
    colors.tab = h(p.onSurfaceVariant);
    colors.tab_active = alpha(p.primary, 0.12);
    colors.tab_active_foreground = h(p.primary);
    colors.tab_foreground = h(p.onSurfaceVariant);
    colors.title_bar = h(p.surfaceContainerLow);
    colors.title_bar_border = h(p.outlineVariant);
    colors.status_bar = h(p.surfaceContainerLow);
    colors.status_bar_border = h(p.outlineVariant);
    colors.popover = h(p.surfaceContainerLow);
    colors.popover_foreground = h(p.onSurface);
    colors.list = h(p.surfaceContainerHigh);
    colors.list_hover = h(p.surfaceContainerHighest);
    colors.list_active = h(p.primaryContainer);
    colors.list_active_border = h(p.primary);
    colors.list_even = h(p.surfaceContainerLow);
    colors.list_head = h(p.surfaceContainerLow);
    colors.list_highlight_foreground = h(p.onPrimaryContainer);
    colors.accordion = h(p.surfaceContainer);
    colors.group_box = h(p.surfaceContainer);
    colors.group_box_foreground = h(p.onSurface);
    colors.description_list_label = h(p.surfaceContainerLowest);
    colors.description_list_label_foreground = h(p.onTertiaryContainer);
    colors.skeleton = h(p.surfaceVariant);
    colors.sidebar = h(p.surfaceContainer);
    colors.sidebar_border = h(p.outline);
    colors.sidebar_foreground = h(p.onSurface);
    colors.sidebar_primary = h(p.primaryContainer);
    colors.sidebar_primary_foreground = h(p.onPrimaryContainer);
    colors.sidebar_accent = h(p.inversePrimary);
    colors.sidebar_accent_foreground = h(p.onPrimary);
    colors.table = h(p.surfaceContainerLow);
    colors.table_head = h(p.surfaceContainerHigh);
    colors.table_even = h(p.surfaceDim);
    colors.table_hover = h(p.surfaceBright);
    colors.table_active = h(p.primaryContainer);
    colors.table_active_border = h(p.primary);
    colors.table_row_border = h(p.outlineVariant);
    colors.chart_1 = h(p.tertiary);
    colors.chart_2 = h(p.secondary);
    colors.chart_3 = h(p.primary);
    colors.chart_4 = h(p.error);
    colors.chart_5 = h(p.ok);
    colors.chart_bullish = h(p.ok);
    colors.chart_bearish = h(p.error);
    colors.chart_grid = h(p.shadow);
    colors.danger = h(p.error);
    colors.danger_foreground = h(p.onError);
    colors.danger_hover = h(p.errorContainer);
    colors.danger_active = h(p.onErrorContainer);
    colors.warning = h(p.warn);
    colors.warning_foreground = h(p.background);
    colors.success = h(p.ok);
    colors.success_foreground = h(p.background);
    colors.info = h(p.secondary);
    colors.info_foreground = h(p.onSecondary);
    colors.button = h(p.surfaceContainerHigh);
    colors.button_hover = h(p.surfaceContainerHighest);
    colors.button_active = h(p.surfaceContainerHighest);
    colors.button_foreground = h(p.onSurface);
    colors.button_primary = h(p.primary);
    colors.button_primary_hover = h(p.primaryContainer);
    colors.button_primary_active = h(p.primaryContainer);
    colors.button_primary_foreground = h(p.onPrimary);
    colors.button_secondary = h(p.secondaryContainer);
    colors.button_secondary_hover = h(p.secondary);
    colors.button_secondary_active = h(p.secondaryContainer);
    colors.button_secondary_foreground = h(p.onSecondaryContainer);
    colors.button_warning = h(p.tertiaryContainer);
    colors.button_warning_hover = h(p.tertiaryContainer);
    colors.button_warning_active = h(p.tertiaryContainer);
    colors.button_warning_foreground = h(p.onTertiary);
    colors.button_info = h(p.inverseSurface);
    colors.button_info_hover = h(p.inverseSurface);
    colors.button_info_active = h(p.inverseSurface);
    colors.button_info_foreground = h(p.inverseOnSurface);
    colors.link = h(p.primary);
    colors.link_hover = h(p.primaryContainer);
    colors.link_active = h(p.primary);
    colors.overlay = alpha(p.scrim, 0.32);
    colors.window_border = h(p.outlineVariant);
    colors.drop_target = alpha(p.primary, 0.2);
    colors.drag_border = h(p.primary);
}
