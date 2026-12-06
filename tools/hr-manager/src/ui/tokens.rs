//! WinUI（Fluent 2）产品令牌，浅色与深色各一套。
//!
//! 数值取自 microsoft-ui-xaml 的
//! `controls/dev/CommonStyles/Common_themeresources_any.xaml`，不要手调色。
//! 面板运行期按系统深浅色选 [`Palette::LIGHT`] 或 [`Palette::DARK`]。
//! 半透明色（layer、card_bg 等）是故意留的：它们铺在 Mica 背板上才有层次。

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{App, Rgba};

/// 一份 WinUI 配色令牌。
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    /// 窗口底色，Mica 不可用时铺在最底层。
    pub window_bg: Rgba,
    /// 铺在 Mica 上的内容层。
    pub layer: Rgba,
    /// 卡片底（CardBackgroundFillColorDefault）。
    pub card_bg: Rgba,
    /// 卡片 1px 描边（CardStrokeColorDefault）。
    pub card_stroke: Rgba,
    /// 控件描边（ControlStrokeColorDefault）。
    pub stroke: Rgba,
    /// 开关关闭态轨道描边（ControlStrongStrokeColorDefault）。
    pub stroke_strong: Rgba,
    /// 行分隔线（DividerStrokeColorDefault）。
    pub divider: Rgba,
    /// 主文字（TextFillColorPrimary）。
    pub ink: Rgba,
    /// 副文字（TextFillColorSecondary）。
    pub ink_secondary: Rgba,
    /// 三级文字（TextFillColorTertiary）。
    pub ink_tertiary: Rgba,
    /// 控件面（ControlFillColorDefault）。
    pub control: Rgba,
    /// 控件悬停（ControlFillColorSecondary）。
    pub control_hover: Rgba,
    /// 列表/导航悬停（SubtleFillColorSecondary）。
    pub subtle_hover: Rgba,
    /// 按下（SubtleFillColorTertiary）。
    pub subtle_pressed: Rgba,
    /// 强调色，默认 WinUI 蓝；后续再接系统强调色。
    pub accent: Rgba,
    /// 强调色上的文字。
    pub on_accent: Rgba,
    /// 危险色。
    pub danger: Rgba,
    /// InfoBar 警告底（SystemFillColorCautionBackground）。
    pub caution_bg: Rgba,
    /// InfoBar 警告前景。
    pub caution: Rgba,
    /// 成功色。
    pub success: Rgba,
}

/// 六位十六进制色，不透明。
const fn rgb(r: u8, g: u8, b: u8) -> Rgba {
    argb(0xFF, r, g, b)
}

/// 八位十六进制色，按 ARGB 排列。
const fn argb(a: u8, r: u8, g: u8, b: u8) -> Rgba {
    Rgba {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a: a as f32 / 255.0,
    }
}

impl Palette {
    /// 浅色令牌。
    pub const LIGHT: Palette = Palette {
        window_bg: rgb(0xF3, 0xF3, 0xF3),
        layer: argb(0x80, 0xFF, 0xFF, 0xFF),
        card_bg: argb(0xB3, 0xFF, 0xFF, 0xFF),
        card_stroke: argb(0x0F, 0x00, 0x00, 0x00),
        stroke: argb(0x0F, 0x00, 0x00, 0x00),
        stroke_strong: argb(0x72, 0x00, 0x00, 0x00),
        divider: argb(0x0F, 0x00, 0x00, 0x00),
        ink: argb(0xE4, 0x00, 0x00, 0x00),
        ink_secondary: argb(0x9E, 0x00, 0x00, 0x00),
        ink_tertiary: argb(0x72, 0x00, 0x00, 0x00),
        control: argb(0xB3, 0xFF, 0xFF, 0xFF),
        control_hover: argb(0x80, 0xF9, 0xF9, 0xF9),
        subtle_hover: argb(0x09, 0x00, 0x00, 0x00),
        subtle_pressed: argb(0x06, 0x00, 0x00, 0x00),
        accent: rgb(0x00, 0x67, 0xC0),
        on_accent: rgb(0xFF, 0xFF, 0xFF),
        danger: rgb(0xC4, 0x2B, 0x1C),
        caution_bg: rgb(0xFF, 0xF4, 0xCE),
        caution: rgb(0x9D, 0x5D, 0x00),
        success: rgb(0x0F, 0x7B, 0x0F),
    };

    /// 深色令牌。
    pub const DARK: Palette = Palette {
        window_bg: rgb(0x20, 0x20, 0x20),
        layer: argb(0x4C, 0x3A, 0x3A, 0x3A),
        card_bg: argb(0x0D, 0xFF, 0xFF, 0xFF),
        card_stroke: argb(0x19, 0x00, 0x00, 0x00),
        stroke: argb(0x12, 0xFF, 0xFF, 0xFF),
        stroke_strong: argb(0x8B, 0xFF, 0xFF, 0xFF),
        divider: argb(0x15, 0xFF, 0xFF, 0xFF),
        ink: rgb(0xFF, 0xFF, 0xFF),
        ink_secondary: argb(0xC5, 0xFF, 0xFF, 0xFF),
        ink_tertiary: argb(0x87, 0xFF, 0xFF, 0xFF),
        control: argb(0x0F, 0xFF, 0xFF, 0xFF),
        control_hover: argb(0x15, 0xFF, 0xFF, 0xFF),
        subtle_hover: argb(0x0F, 0xFF, 0xFF, 0xFF),
        subtle_pressed: argb(0x0A, 0xFF, 0xFF, 0xFF),
        accent: rgb(0x4C, 0xC2, 0xFF),
        on_accent: rgb(0x00, 0x21, 0x3B),
        danger: rgb(0xFF, 0x99, 0xA4),
        caution_bg: rgb(0x43, 0x35, 0x19),
        caution: rgb(0xFC, 0xE1, 0x00),
        success: rgb(0x6C, 0xCB, 0x5F),
    };

    /// 按当前 gpui-kit 主题选浅色或深色。
    pub fn current(cx: &App) -> Self {
        if cx.theme().is_dark() {
            Self::DARK
        } else {
            Self::LIGHT
        }
    }
}

/// 正文与控件字族。
pub const FONT_TEXT: &str = "Segoe UI Variable Text";
/// 标题与心率大数字字族。
pub const FONT_DISPLAY: &str = "Segoe UI Variable Display";
/// 字族回退顺序，交给 gpui 解决缺字（中文落到 YaHei）。
pub const FONT_FALLBACKS: [&str; 4] = [
    FONT_TEXT,
    "Segoe UI",
    "Microsoft YaHei UI",
    "Microsoft YaHei",
];

/// 正文字号。
pub const TEXT_SIZE: f32 = 14.0;
/// 副文本字号。
pub const SMALL_SIZE: f32 = 12.0;
/// 区块标题字号。
pub const SECTION_SIZE: f32 = 20.0;
/// 页面标题字号。
pub const PAGE_SIZE: f32 = 28.0;
/// 心率大数字字号。
pub const BPM_SIZE: f32 = 56.0;
/// 控件圆角。
pub const RADIUS: f32 = 4.0;
/// 卡片圆角。
pub const RADIUS_CARD: f32 = 8.0;

/// 把 `top` 以 alpha 合成到不透明的 `base` 上，得到一块不透明色。
///
/// 弹出层和对话框需要实底：Mica 背板下若用半透明卡片色，菜单里的字会
/// 被后面的内容干扰。
pub fn over(base: Rgba, top: Rgba) -> Rgba {
    let a = top.a + base.a * (1.0 - top.a);
    if a <= 0.0 {
        return Rgba {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.0,
        };
    }
    let mix = |t: f32, b: f32| (t * top.a + b * base.a * (1.0 - top.a)) / a;
    Rgba {
        r: mix(top.r, base.r),
        g: mix(top.g, base.g),
        b: mix(top.b, base.b),
        a,
    }
}

/// 内容层铺在窗口底色上的不透明结果。
pub fn surface(p: &Palette) -> Rgba {
    over(p.window_bg, p.layer)
}

/// 同一个颜色换不透明度。
pub fn with_alpha(color: Rgba, a: f32) -> Rgba {
    Rgba { a, ..color }
}

/// 强调色悬停：WinUI 的 AccentFillColorSecondary，同色相降到 90%。
pub fn accent_hover(p: &Palette) -> Rgba {
    with_alpha(p.accent, 0.9)
}

/// 强调色按下：WinUI 的 AccentFillColorTertiary，同色相降到 80%。
pub fn accent_pressed(p: &Palette) -> Rgba {
    with_alpha(p.accent, 0.8)
}
