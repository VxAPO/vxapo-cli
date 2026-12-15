//! verify/watchdog.rs — 超时预算、看门狗线程与回滚判定

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// 全局看门狗下限（秒）：无论任何线程/COM 调用卡死，进程都在该时间内强制终止。
const GLOBAL_WATCHDOG_SECS: u64 = 20;
/// 看门狗相对 `--timeout` 的安全余量（秒）。
const WATCHDOG_MARGIN_SECS: u64 = 30;
/// 看门狗上限（秒）：极大 `--timeout` 下避免睡眠时长溢出。
const MAX_WATCHDOG_SECS: u64 = 24 * 60 * 60;

/// 生效的验证预算：下限 1 秒（`--timeout=0` 不会跳过全部尝试）。
pub(super) fn effective_timeout_secs(timeout_secs: u64) -> u64 {
    timeout_secs.max(1)
}

/// 看门狗时长：取 `max(20s, timeout + 30s)` 并封顶 24h。
pub(super) fn watchdog_secs(timeout_secs: u64) -> u64 {
    GLOBAL_WATCHDOG_SECS
        .max(timeout_secs.saturating_add(WATCHDOG_MARGIN_SECS))
        .min(MAX_WATCHDOG_SECS)
}

/// 截止时间：`Instant + Duration` 溢出时返回 `None`（视为无预算上限，按模式顺序跑完）。
pub(super) fn compute_deadline(now: Instant, timeout_secs: u64) -> Option<Instant> {
    now.checked_add(Duration::from_secs(timeout_secs))
}

/// 失败回滚条件：至少尝试过一轮且确实写入过安装配置。
pub(super) fn should_rollback(attempts: u32, wrote_any: bool) -> bool {
    attempts > 0 && wrote_any
}

/// 看门狗线程：持有 `stop` 标志，Drop 时通知退出（成功路径不留下会 abort 的线程）。
pub(super) struct Watchdog {
    stop: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl Watchdog {
    pub(super) fn start(secs: u64) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::clone(&stop);
        let handle = std::thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(secs);
            while !stop_flag.load(Ordering::Relaxed) {
                let now = Instant::now();
                if now >= deadline {
                    std::process::abort();
                }
                let step = (deadline - now).min(Duration::from_millis(100));
                std::thread::sleep(step);
            }
        });
        Self {
            stop,
            handle: Some(handle),
        }
    }
}

impl Drop for Watchdog {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effective_timeout_clamps_zero_to_one() {
        assert_eq!(effective_timeout_secs(0), 1);
        assert_eq!(effective_timeout_secs(1), 1);
        assert_eq!(effective_timeout_secs(180), 180);
    }

    #[test]
    fn watchdog_covers_timeout_with_margin() {
        assert_eq!(watchdog_secs(1), 31);
        assert_eq!(watchdog_secs(60), 90);
        assert!(watchdog_secs(60) > 20);
    }

    #[test]
    fn watchdog_handles_extreme_timeout_without_overflow() {
        assert_eq!(watchdog_secs(u64::MAX), MAX_WATCHDOG_SECS);
    }

    #[test]
    fn deadline_overflow_yields_none() {
        let now = Instant::now();
        assert!(compute_deadline(now, 1).is_some());
        assert!(compute_deadline(now, u64::MAX).is_none());
    }

    #[test]
    fn rollback_requires_attempt_and_write() {
        assert!(!should_rollback(0, false));
        assert!(!should_rollback(0, true));
        assert!(!should_rollback(1, false));
        assert!(should_rollback(1, true));
    }

    #[test]
    fn watchdog_drop_stops_thread_without_abort() {
        let watchdog = Watchdog::start(60);
        drop(watchdog);
    }
}
