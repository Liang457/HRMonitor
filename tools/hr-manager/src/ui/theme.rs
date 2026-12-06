//! 把 WinUI 产品令牌灌进 gpui-kit 的语义主题与旧字段。
//!
//! 组件库还在读 `ThemeColor` 上的一批旧字段（switch、tab、table、scrollbar 等），
//! 所以除了 `apply_semantic_tokens`，这里也按 WinUI 的观感把旧字段补齐。
//! 窗口根节点的背景由 [`install_surface`] 接管：Mica 可用时保持透明，让背板透出来。

use std::sync::OnceLock;

use gpui_kit::base::{Root, RootPlugin};
use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::{
    div, px, transparent_black, App, Context, Div, FontFallbacks, Hsla, IntoElement,
    Refineable as _, Render, Rgba, SharedString, Stateful, StyleRefinement, Styled as _, Window,
};

use crate::ui::tokens::{
    self, Palette, FONT_DISPLAY, FONT_FALLBACKS, FONT_TEXT, RADIUS, RADIUS_CARD, TEXT_SIZE,
};
use crate::win;

fn h(c: Rgba) -> Hsla {
    c.into()
}

/// 系统当前是深色还是浅色。读不到默认深色，与面板原行为一致。
pub fn system_mode() -> ThemeMode {
    if win::system_is_dark() {
        ThemeMode::Dark
    } else {
        ThemeMode::Light
    }
}

static DISPLAY_FAMILY: OnceLock<SharedString> = OnceLock::new();

/// 标题与心率大数字用的字族，已按本机安装情况解析。
pub fn display_family() -> SharedString {
    DISPLAY_FAMILY
        .get()
        .cloned()
        .unwrap_or_else(|| SharedString::new_static(FONT_DISPLAY))
}

/// 字族候选里第一个本机装了的。装载列表来自目标系统，缺字体时退回排序末尾。
fn resolve_family(cx: &App, candidates: &[&'static str]) -> Option<SharedString> {
    let installed = cx.text_system().all_font_names();
    candidates
        .iter()
        .find(|name| installed.iter().any(|font| font.as_str() == **name))
        .map(|name| SharedString::new_static(*name))
}

/// 应用一套 WinUI 令牌。
pub fn apply(mode: ThemeMode, window: Option<&mut Window>, cx: &mut App) {
    let p = match mode {
        ThemeMode::Dark => Palette::DARK,
        ThemeMode::Light => Palette::LIGHT,
    };

    // 先切模式；Theme::change 会载入内置主题，随后再覆盖成产品令牌。
    Theme::change(mode, window, cx);

    let text = resolve_family(cx, &[FONT_TEXT, "Segoe UI", "Microsoft YaHei UI"])
        .unwrap_or_else(|| SharedString::new_static("Segoe UI"));
    let display = resolve_family(
        cx,
        &[FONT_DISPLAY, FONT_TEXT, "Segoe UI", "Microsoft YaHei UI"],
    )
    .unwrap_or_else(|| text.clone());
    let _ = DISPLAY_FAMILY.set(display);

    let theme = Theme::global_mut(cx);
    let mut semantic = theme.semantic_tokens();
    semantic.colors.background = h(p.window_bg);
    semantic.colors.foreground = h(p.ink);
    // 弹出层与对话框要实底，不能把后面的内容透进来。
    semantic.colors.surface = h(tokens::surface(&p));
    semantic.colors.surface_foreground = h(p.ink);
    semantic.colors.primary = h(p.accent);
    semantic.colors.primary_foreground = h(p.on_accent);
    semantic.colors.secondary = h(p.control);
    semantic.colors.secondary_foreground = h(p.ink);
    semantic.colors.muted = h(p.layer);
    semantic.colors.muted_foreground = h(p.ink_secondary);
    semantic.colors.accent = h(p.subtle_hover);
    semantic.colors.accent_foreground = h(p.ink);
    semantic.colors.destructive = h(p.danger);
    semantic.colors.destructive_foreground = h(p.on_accent);
    semantic.colors.border = h(p.stroke);
    semantic.colors.input = h(p.control);
    semantic.colors.ring = h(p.accent);
    semantic.colors.selection = h(p.accent).opacity(0.22);
    semantic.typography.md.size = px(TEXT_SIZE);
    semantic.typography.sans = text;
    semantic.radius.md = px(RADIUS);
    semantic.radius.lg = px(RADIUS_CARD);
    theme.apply_semantic_tokens(&semantic);

    // 旧字段：组件库的 Tab、按钮、表格、滚动条还在读。
    // 按钮变体读的是 primary/secondary/button_* 这些角色，内置主题里 primary 是
    // neutral-900（近黑），不覆盖的话"主要按钮"会画成黑底。
    theme.colors.primary = h(p.accent);
    theme.colors.primary_foreground = h(p.on_accent);
    theme.colors.primary_hover = h(tokens::accent_hover(&p));
    theme.colors.primary_active = h(tokens::accent_pressed(&p));
    theme.colors.secondary = h(p.control);
    theme.colors.secondary_foreground = h(p.ink);
    theme.colors.secondary_hover = h(p.control_hover);
    theme.colors.secondary_active = h(p.control_hover);
    theme.colors.button = h(p.control);
    theme.colors.button_hover = h(p.control_hover);
    theme.colors.button_active = h(p.control_hover);
    theme.colors.button_foreground = h(p.ink);
    theme.colors.button_primary = h(p.accent);
    theme.colors.button_primary_hover = h(tokens::accent_hover(&p));
    theme.colors.button_primary_active = h(tokens::accent_pressed(&p));
    theme.colors.button_primary_foreground = h(p.on_accent);
    theme.colors.button_secondary = h(p.control);
    theme.colors.button_secondary_hover = h(p.control_hover);
    theme.colors.button_secondary_active = h(p.control_hover);
    theme.colors.button_secondary_foreground = h(p.ink);
    theme.colors.button_danger = h(p.danger);
    theme.colors.button_danger_hover = h(p.danger);
    theme.colors.button_danger_active = h(p.danger);
    theme.colors.button_danger_foreground = gpui_kit::white();
    theme.colors.caret = h(p.accent);
    theme.colors.link = h(p.accent);
    theme.colors.link_hover = h(tokens::accent_hover(&p));
    theme.colors.group_box = h(p.layer);
    theme.colors.list = h(p.card_bg);
    theme.colors.list_hover = h(p.subtle_hover);
    theme.colors.list_active = h(p.subtle_hover);
    theme.colors.list_active_border = h(p.accent);
    theme.colors.list_even = h(p.layer);
    theme.colors.list_head = h(p.layer);
    theme.colors.table = h(p.layer).opacity(0.0);
    theme.colors.table_head = h(p.layer).opacity(0.0);
    theme.colors.table_head_foreground = h(p.ink_secondary);
    theme.colors.table_hover = h(p.subtle_hover);
    theme.colors.table_even = h(p.layer).opacity(0.0);
    theme.colors.table_row_border = h(p.divider).opacity(0.0);
    theme.colors.table_active = h(p.accent).opacity(0.15);
    theme.colors.table_active_border = h(p.accent).opacity(0.0);
    // 开关关掉时必须和打开时不同：轨道底用强描边，滑块用副文字。
    theme.colors.switch = h(p.stroke_strong);
    theme.colors.switch_thumb = h(p.ink_secondary);
    theme.colors.tab_foreground = h(p.ink_secondary);
    theme.colors.tab_active_foreground = h(p.ink);
    theme.colors.tab_active = h(p.control);
    theme.colors.tab_bar = h(p.control);
    theme.colors.tab_bar_segmented = h(tokens::surface(&p));
    theme.colors.title_bar = h(p.layer).opacity(0.0);
    theme.colors.title_bar_border = h(p.divider).opacity(0.0);
    theme.colors.scrollbar = h(p.layer).opacity(0.0);
    theme.colors.scrollbar_thumb = h(p.stroke_strong);
    theme.colors.scrollbar_thumb_hover = h(p.ink_tertiary);
    theme.colors.sidebar = h(p.layer).opacity(0.0);
    theme.colors.sidebar_border = h(p.divider).opacity(0.0);
    theme.colors.sidebar_foreground = h(p.ink);
    theme.colors.sidebar_primary = h(p.subtle_hover);
    theme.colors.sidebar_primary_foreground = h(p.ink);
    theme.colors.sidebar_accent = h(p.accent);
    theme.colors.sidebar_accent_foreground = h(p.on_accent);
    // 关闭按钮悬停：Windows 红底白字，两种模式一致。
    theme.colors.danger = h(p.danger);
    theme.colors.danger_hover = h(gpui_kit::rgb(0xC4_2B_1C));
    theme.colors.danger_active = h(gpui_kit::rgb(0xC4_2B_1C)).opacity(0.9);
    theme.colors.danger_foreground = gpui_kit::white();
    theme.colors.overlay = h(p.window_bg).opacity(0.28);
    theme.radius = px(RADIUS);
    theme.radius_lg = px(RADIUS_CARD);
    theme.font_size = px(TEXT_SIZE);
    theme.tokens = theme.colors.into();
    Theme::sync_base(cx);
}

/// 字族回退只建一次。
fn fallbacks() -> FontFallbacks {
    static FALLBACKS: OnceLock<FontFallbacks> = OnceLock::new();
    FALLBACKS
        .get_or_init(|| {
            let list = FONT_FALLBACKS.iter().map(|name| name.to_string()).collect();
            FontFallbacks::from_fonts(list)
        })
        .clone()
}

/// 注册窗口根节点的表现层插件：字体回退，以及 Mica 下透明根背景。
pub fn install_surface(cx: &mut App) {
    Root::register_plugin(cx, |_, _| PanelSurface);
}

struct PanelSurface;

impl Render for PanelSurface {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

impl RootPlugin for PanelSurface {
    fn style(&self, surface: &mut Stateful<Div>, _window: &mut Window, _cx: &mut App) {
        surface.text_style().font_fallbacks = Some(fallbacks());
        if win::mica_supported() {
            // 根节点默认铺主题背景；Mica 下必须让出这一层。
            surface
                .style()
                .refine(&StyleRefinement::default().bg(transparent_black()));
        }
    }
}
