//! Material Theme Builder 导出的 MD3 暗色配色令牌（种子色浅粉）。
//!
//! 由 Material Theme Builder 导出的 dark.css 机械转换，勿手改。面板只有暗色一套，
//! 因此只有 [`Palette::DARK`]；`ok` / `warn` 是原面板自用的两个语义色。

// 字段名刻意与 MD3 角色/原 CSS 变量同名（primaryContainer 等），便于逐条对照。
#![allow(non_snake_case)]

use gpui_kit::Rgba;

/// 一份配色令牌，字段名与 MD3 角色一一对应。
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub primary: Rgba,
    pub surfaceTint: Rgba,
    pub onPrimary: Rgba,
    pub primaryContainer: Rgba,
    pub onPrimaryContainer: Rgba,
    pub secondary: Rgba,
    pub onSecondary: Rgba,
    pub secondaryContainer: Rgba,
    pub onSecondaryContainer: Rgba,
    pub tertiary: Rgba,
    pub onTertiary: Rgba,
    pub tertiaryContainer: Rgba,
    pub onTertiaryContainer: Rgba,
    pub error: Rgba,
    pub onError: Rgba,
    pub errorContainer: Rgba,
    pub onErrorContainer: Rgba,
    pub background: Rgba,
    pub onBackground: Rgba,
    pub surface: Rgba,
    pub onSurface: Rgba,
    pub surfaceVariant: Rgba,
    pub onSurfaceVariant: Rgba,
    pub outline: Rgba,
    pub outlineVariant: Rgba,
    pub shadow: Rgba,
    pub scrim: Rgba,
    pub inverseSurface: Rgba,
    pub inverseOnSurface: Rgba,
    pub inversePrimary: Rgba,
    pub surfaceDim: Rgba,
    pub surfaceBright: Rgba,
    pub surfaceContainerLowest: Rgba,
    pub surfaceContainerLow: Rgba,
    pub surfaceContainer: Rgba,
    pub surfaceContainerHigh: Rgba,
    pub surfaceContainerHighest: Rgba,
    /// 面板自用语义色：运行中
    pub ok: Rgba,
    /// 面板自用语义色：警告 / 未运行
    pub warn: Rgba,
}

const fn rgb(r: u8, g: u8, b: u8) -> Rgba {
    Rgba {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a: 1.0,
    }
}

impl Palette {
    /// 暗色令牌，逐条对应 `theme-export/dark.css`。
    pub const DARK: Palette = Palette {
        primary: rgb(255, 178, 183),
        surfaceTint: rgb(255, 178, 183),
        onPrimary: rgb(86, 29, 36),
        primaryContainer: rgb(114, 51, 57),
        onPrimaryContainer: rgb(255, 218, 219),
        secondary: rgb(230, 189, 190),
        onSecondary: rgb(68, 41, 43),
        secondaryContainer: rgb(92, 63, 65),
        onSecondaryContainer: rgb(255, 218, 219),
        tertiary: rgb(231, 192, 142),
        onTertiary: rgb(67, 44, 6),
        tertiaryContainer: rgb(92, 66, 26),
        onTertiaryContainer: rgb(255, 221, 179),
        error: rgb(255, 180, 171),
        onError: rgb(105, 0, 5),
        errorContainer: rgb(147, 0, 10),
        onErrorContainer: rgb(255, 218, 214),
        background: rgb(26, 17, 18),
        onBackground: rgb(240, 222, 222),
        surface: rgb(26, 17, 18),
        onSurface: rgb(240, 222, 222),
        surfaceVariant: rgb(82, 67, 68),
        onSurfaceVariant: rgb(215, 193, 194),
        outline: rgb(159, 140, 141),
        outlineVariant: rgb(82, 67, 68),
        shadow: rgb(0, 0, 0),
        scrim: rgb(0, 0, 0),
        inverseSurface: rgb(240, 222, 222),
        inverseOnSurface: rgb(56, 46, 46),
        inversePrimary: rgb(143, 74, 79),
        surfaceDim: rgb(26, 17, 18),
        surfaceBright: rgb(65, 55, 55),
        surfaceContainerLowest: rgb(20, 12, 12),
        surfaceContainerLow: rgb(34, 25, 26),
        surfaceContainer: rgb(39, 29, 30),
        surfaceContainerHigh: rgb(50, 40, 40),
        surfaceContainerHighest: rgb(61, 50, 50),
        ok: rgb(126, 204, 154),
        warn: rgb(231, 192, 142),
    };
}
