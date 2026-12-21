// src/hidden_release.rs —— 面板连续不可见满时限后的自动销毁计时。
//
// 平台无关、零依赖：只用 Instant/Duration，Linux 上可单文件跑测试
// （rustc --test src/hidden_release.rs）。「可见」怎么判、窗口怎么销毁、
// 内存怎么归还都是 gui.rs / win.rs 的事，这里只管两样：计时与归还标志。
//
// 一轮的流程（gui.rs 每秒问一次 due）：
//   * 可见 → 刷新计时、清归还标志，返回 false；
//   * 不可见且未归还且满 limit → 返回 true，调用方动手：能销毁就销毁窗口，
//     本轮到此为止；下一拍 due 仍是 true（标志还没动），这一拍才归还内存
//     并 mark_released；
//   * 归还之后不再放行，直到面板重新可见。

use std::time::{Duration, Instant};

/// 面板连续不可见多久算到期：5 分钟
pub const DEFAULT_SECS: u64 = 300;

/// 覆盖时限的环境变量：正整数秒。只给真机验收缩短等待用，
/// 不进设置界面、不写配置文件。
pub const ENV_SECS: &str = "HR_MANAGER_HIDDEN_RELEASE_SECS";

/// 当前期限。环境变量设了正整数秒就用它；没设、解析失败或为 0 都用默认。
pub fn limit() -> Duration {
    limit_from(std::env::var(ENV_SECS).ok().as_deref())
}

/// limit() 的纯函数部分，测试不碰进程环境变量。
fn limit_from(raw: Option<&str>) -> Duration {
    let secs = raw
        .and_then(|v| v.trim().parse::<u64>().ok())
        .filter(|secs| *secs > 0)
        .unwrap_or(DEFAULT_SECS);
    Duration::from_secs(secs)
}

/// 面板隐藏计时器。字段私有，只能经 due / mark_released 推进。
pub struct HiddenRelease {
    /// 最近一次确认可见的时刻；不可见的时长从这里起算
    last_visible: Instant,
    /// 本轮已经归还过内存：面板重新可见之前不再放行
    released: bool,
}

impl HiddenRelease {
    /// now 由调用方传入，测试里才能拨表。
    pub fn new(now: Instant) -> Self {
        HiddenRelease {
            last_visible: now,
            released: false,
        }
    }

    /// 到没到该动手的时候。
    ///
    /// 返回 true 时**不改** released：销毁窗口后的下一拍还要靠它再放行一次
    /// 去归还内存，调用方归还完才 mark_released。
    pub fn due(&mut self, now: Instant, visible: bool, limit: Duration) -> bool {
        if visible {
            self.last_visible = now;
            self.released = false;
            return false;
        }
        !self.released && now.saturating_duration_since(self.last_visible) >= limit
    }

    /// 本轮内存已归还；面板重新可见前不再放行。
    pub fn mark_released(&mut self) {
        self.released = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIMIT: Duration = Duration::from_secs(300);

    /// 测试用的时钟：base 加偏移，不依赖真实流逝。
    fn at(base: Instant, secs: u64) -> Instant {
        base + Duration::from_secs(secs)
    }

    /// 可见会复位计时：差一秒到期时可见了一下，就得从头再数 300 秒。
    #[test]
    fn visible_resets_timer() {
        let base = Instant::now();
        let mut s = HiddenRelease::new(base);
        assert!(!s.due(at(base, 299), false, LIMIT));
        assert!(!s.due(at(base, 300), true, LIMIT));
        assert!(!s.due(at(base, 599), false, LIMIT));
        assert!(s.due(at(base, 600), false, LIMIT));
    }

    /// 未到时限不放行。
    #[test]
    fn not_due_before_limit() {
        let base = Instant::now();
        let mut s = HiddenRelease::new(base);
        assert!(!s.due(at(base, 0), false, LIMIT));
        assert!(!s.due(at(base, 299), false, LIMIT));
        assert!(!s.due(at(base, 300) - Duration::from_millis(1), false, LIMIT));
    }

    /// 到时限放行，且在 mark_released 之前持续放行（销毁窗口后的下一拍靠这个归还内存）。
    #[test]
    fn due_persists_until_mark_released() {
        let base = Instant::now();
        let mut s = HiddenRelease::new(base);
        assert!(s.due(at(base, 300), false, LIMIT));
        assert!(s.due(at(base, 301), false, LIMIT));
        assert!(s.due(at(base, 3600), false, LIMIT));
    }

    /// mark_released 之后不再放行。
    #[test]
    fn no_due_after_mark_released() {
        let base = Instant::now();
        let mut s = HiddenRelease::new(base);
        assert!(s.due(at(base, 300), false, LIMIT));
        s.mark_released();
        assert!(!s.due(at(base, 301), false, LIMIT));
        assert!(!s.due(at(base, 100_000), false, LIMIT));
    }

    /// 重新可见后再次到时限会再放行：计时与归还标志一起复位。
    #[test]
    fn due_again_after_revisible() {
        let base = Instant::now();
        let mut s = HiddenRelease::new(base);
        assert!(s.due(at(base, 300), false, LIMIT));
        s.mark_released();
        assert!(!s.due(at(base, 400), true, LIMIT));
        assert!(!s.due(at(base, 699), false, LIMIT));
        assert!(s.due(at(base, 700), false, LIMIT));
    }

    /// 环境变量：正整数生效；没设、解析失败、0、负数都回落到默认。
    #[test]
    fn limit_from_env_rules() {
        assert_eq!(limit_from(None), LIMIT);
        assert_eq!(limit_from(Some("60")), Duration::from_secs(60));
        assert_eq!(limit_from(Some("0")), LIMIT);
        assert_eq!(limit_from(Some("-5")), LIMIT);
        assert_eq!(limit_from(Some("abc")), LIMIT);
        assert_eq!(limit_from(Some("")), LIMIT);
    }
}
