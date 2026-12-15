//! verify/mod.rs — `install --verify`：写入 → 整服重启 → 管道验证 → 计分重试
//!
//! 流程（EAPO DeviceTestThread 同构）：
//! 每模式：`write_install_config`（纯注册表写入）→ SCM 停/启 AudioSrv（带依赖服务
//! 与轮询）→ 建命名管道 + 写 `HKLM\SOFTWARE\VxAPO\DeviceTestPipeName` →
//! `IMMDevice→IAudioClient` 触发 audiodg 建图 → driver DLL Initialize 回连管道上报
//! 阶段 → 计分；未满分则覆写下一模式重试；全部失败保留最高分配置并确保服务运行。
//!
//! 事件输出：每行一条 JSON，同时打 stdout 与 `--progress-file`（App 提权路径读取）。

mod events;
mod pipe;
mod pipe_reg;
mod rollback;
mod score;
mod trigger;

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use serde_json::json;

use vxapo_driver::{
    ChildApoKind, Flow, InstallConfig, InstallMode, enumerate_devices, read_child_apo_guid,
    write_install_config,
};
use vxapo_protocol::{CliOk, InstallProgressEvent, ServiceAction};

use crate::commands::DeviceRef;
use crate::i18n::tr;
use crate::mode::mode_str;

use events::append_progress;
pub(crate) use events::{EventSink, emit_phase, trace_emit};
use pipe::{collect_reports, start_pipe_servers};
use pipe_reg::{
    clear_stale_test_pipe_name, clear_test_pipe_name, unique_pipe_name, write_test_pipe_name,
};
use rollback::{capture_pre_install_slots, rollback_install};
use score::{PipeReport, mode_order, score_of};
use trigger::trigger_apo_load;

/// 阶段超时（秒）：安装必须快速给出结果，失败时同样及时返回。
const STOP_TIMEOUT_SECS: u32 = 3;
const START_TIMEOUT_SECS: u32 = 5;
/// 服务 RUNNING 后等待音频引擎就绪的静默时间（毫秒），降低触发时阻塞概率。
const POST_SERVICE_SETTLE_MS: u64 = 300;
/// 全局看门狗下限（秒）：无论任何线程/COM 调用卡死，进程都在该时间内强制终止。
const GLOBAL_WATCHDOG_SECS: u64 = 20;
/// 看门狗相对 `--timeout` 的安全余量（秒）。
const WATCHDOG_MARGIN_SECS: u64 = 30;
/// 看门狗上限（秒）：极大 `--timeout` 下避免睡眠时长溢出。
const MAX_WATCHDOG_SECS: u64 = 24 * 60 * 60;

/// 生效的验证预算：下限 1 秒（`--timeout=0` 不会跳过全部尝试）。
fn effective_timeout_secs(timeout_secs: u64) -> u64 {
    timeout_secs.max(1)
}

/// 看门狗时长：取 `max(20s, timeout + 30s)` 并封顶 24h。
fn watchdog_secs(timeout_secs: u64) -> u64 {
    GLOBAL_WATCHDOG_SECS
        .max(timeout_secs.saturating_add(WATCHDOG_MARGIN_SECS))
        .min(MAX_WATCHDOG_SECS)
}

/// 截止时间：`Instant + Duration` 溢出时返回 `None`（视为无预算上限，按模式顺序跑完）。
fn compute_deadline(now: Instant, timeout_secs: u64) -> Option<Instant> {
    now.checked_add(Duration::from_secs(timeout_secs))
}

/// 失败回滚条件：至少尝试过一轮且确实写入过安装配置。
fn should_rollback(attempts: u32, wrote_any: bool) -> bool {
    attempts > 0 && wrote_any
}

/// 端点是否采集设备：以 driver 枚举的 `EndpointInfo.flow` 为准。
fn is_capture_device(guid: &str) -> bool {
    enumerate_devices()
        .ok()
        .and_then(|devices| {
            devices.into_iter().find_map(|d| {
                d.endpoint
                    .as_ref()
                    .filter(|e| e.endpoint_guid.eq_ignore_ascii_case(guid))
                    .map(|e| e.flow)
            })
        })
        .map(|flow| matches!(flow, Flow::Capture))
        .unwrap_or(false)
}

/// 看门狗线程：持有 `stop` 标志，Drop 时通知退出（成功路径不留下会 abort 的线程）。
struct Watchdog {
    stop: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl Watchdog {
    fn start(secs: u64) -> Self {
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

/// `install --verify` 主流程。成功返回 Ok；全部模式未通过返回 Err（退出码 1）。
pub(crate) fn install_verify(
    dev: &DeviceRef,
    config: &InstallConfig,
    timeout_secs: u64,
    progress_file: Option<&Path>,
    json: bool,
) -> Result<(), String> {
    let timeout_secs = effective_timeout_secs(timeout_secs);
    // 全局看门狗：与 `--timeout` 一致（timeout + 安全余量），极大值封顶。
    let _watchdog = Watchdog::start(watchdog_secs(timeout_secs));

    let deadline = compute_deadline(Instant::now(), timeout_secs);
    let is_capture = is_capture_device(&dev.guid);
    let max_score: u32 = if is_capture { 22 } else { 33 };
    let mut sink = EventSink::new(progress_file);
    // 安装前槽位原值：验证失败回滚时写回，保留设备原有第三方 APO。
    let saved_slots = capture_pre_install_slots(&dev.guid);

    let modes = mode_order(config.install_mode);
    let mut best_score: u32 = 0;
    let mut best_mode: Option<InstallMode> = None;
    let mut attempts: u32 = 0;
    let mut wrote_any = false;

    for (idx, mode) in modes.iter().enumerate() {
        if deadline.is_some_and(|d| Instant::now() > d) {
            break;
        }
        attempts += 1;
        let mut mode_config = config.clone();
        mode_config.install_mode = *mode;
        let mode_name = mode_str(*mode);

        // 1. 纯注册表写入（覆盖安装天然安全，可直接执行）。
        sink.emit(InstallProgressEvent::InstallWrite {
            mode: mode_name.to_string(),
        });
        if let Err(e) = write_install_config(&dev.guid, &dev.name, &dev.connection, &mode_config) {
            return fail_verify(
                dev,
                &mut sink,
                &saved_slots,
                attempts,
                wrote_any,
                best_mode,
                best_score,
                format!("写入安装配置失败：{e}"),
            );
        }
        wrote_any = true;

        // 2. 停 AudioSrv（含依赖服务）。
        sink.emit(InstallProgressEvent::Service {
            action: ServiceAction::Stopping,
        });
        if let Err(e) = vxapo_driver::stop_audio_service_with_dependents(STOP_TIMEOUT_SECS) {
            return fail_verify(
                dev,
                &mut sink,
                &saved_slots,
                attempts,
                wrote_any,
                best_mode,
                best_score,
                format!("停止音频服务失败：{e}"),
            );
        }
        sink.emit(InstallProgressEvent::Service {
            action: ServiceAction::Stopped,
        });

        // 3. 启动 AudioSrv（含依赖服务，轮询 RUNNING）。
        sink.emit(InstallProgressEvent::Service {
            action: ServiceAction::Starting,
        });
        if let Err(e) = vxapo_driver::start_audio_service_with_dependents(START_TIMEOUT_SECS) {
            return fail_verify(
                dev,
                &mut sink,
                &saved_slots,
                attempts,
                wrote_any,
                best_mode,
                best_score,
                format!("启动音频服务失败：{e}"),
            );
        }
        sink.emit(InstallProgressEvent::Service {
            action: ServiceAction::Running,
        });
        // SCM 报 RUNNING 不代表音频引擎已就绪：先静默等待，避免后续
        // IMMDevice/IAudioClient 激活在引擎启动窗口内无限期阻塞。
        std::thread::sleep(Duration::from_millis(POST_SERVICE_SETTLE_MS));

        // 4. 管道验证（建管道 → 触发 → 收集 → 清理）。
        let expected_premix = read_child_apo_guid(&dev.guid, ChildApoKind::PreMix).is_some();
        let expected_postmix = read_child_apo_guid(&dev.guid, ChildApoKind::PostMix).is_some();
        let report = match run_pipe_verify(PipeVerifyInput {
            guid: &dev.guid,
            is_capture,
            expected_premix,
            expected_postmix,
            mode_name,
            sink: &mut sink,
        }) {
            Ok(report) => report,
            Err(e) => {
                return fail_verify(
                    dev,
                    &mut sink,
                    &saved_slots,
                    attempts,
                    wrote_any,
                    best_mode,
                    best_score,
                    e,
                );
            }
        };

        // 5. 计分与事件。
        let score = score_of(&report, is_capture, expected_premix, expected_postmix);
        // 用户端只接收 mode；计分仅内部用于模式重试与 complete 事件。
        sink.emit(InstallProgressEvent::Test {
            mode: mode_name.to_string(),
            pipe: None,
        });
        if score > best_score {
            best_score = score;
            best_mode = Some(*mode);
        }

        if score == max_score {
            sink.emit(InstallProgressEvent::Complete {
                success: true,
                mode: Some(mode_name.to_string()),
                score: Some(score),
                attempts,
                best_mode: None,
                best_score: None,
            });
            if json {
                println!(
                    "{}",
                    CliOk::new(&dev.guid, tr("已安装", "Installed"))
                        .with_mode(mode_name)
                        .to_json()
                );
            }
            return Ok(());
        }
        if let Some(next) = modes.get(idx + 1) {
            sink.emit(InstallProgressEvent::Retry {
                from: mode_name.to_string(),
                to: mode_str(*next).to_string(),
                reason: Some(format!("score {score} < {max_score}")),
            });
        }
    }

    // 全部失败：回滚注册表（卸载 VxAPO 并恢复安装前槽位），确保服务运行后报告失败。
    fail_verify(
        dev,
        &mut sink,
        &saved_slots,
        attempts,
        wrote_any,
        best_mode,
        best_score,
        tr(
            "所有安装模式均未通过验证",
            "All install modes failed verification",
        )
        .to_string(),
    )
}

/// 统一失败路径：按条件回滚、确保音频服务运行、发 `Complete{success:false}`，再返回错误。
#[allow(clippy::too_many_arguments)]
fn fail_verify(
    dev: &DeviceRef,
    sink: &mut EventSink,
    saved_slots: &[(String, vxapo_driver::RegValue)],
    attempts: u32,
    wrote_any: bool,
    best_mode: Option<InstallMode>,
    best_score: u32,
    message: String,
) -> Result<(), String> {
    if should_rollback(attempts, wrote_any) {
        for warning in rollback_install(&dev.guid, saved_slots) {
            append_progress(sink.progress_file(), &format!("⚠ {warning}"));
        }
    }
    let _ = vxapo_driver::start_audio_service_with_dependents(START_TIMEOUT_SECS);
    let _ = vxapo_driver::ensure_audio_service_running();
    sink.emit(InstallProgressEvent::Complete {
        success: false,
        mode: None,
        score: None,
        attempts,
        best_mode: best_mode.map(|m| mode_str(m).to_string()),
        best_score: Some(best_score),
    });
    Err(message)
}

/// 单模式管道验证输入。
struct PipeVerifyInput<'a, 'b> {
    guid: &'a str,
    is_capture: bool,
    expected_premix: bool,
    expected_postmix: bool,
    mode_name: &'a str,
    sink: &'b mut EventSink<'a>,
}

/// 单模式管道验证：建管道 → 写注册表 → 触发 APO 加载 → 收集上报 → 清理。
fn run_pipe_verify(input: PipeVerifyInput<'_, '_>) -> Result<PipeReport, String> {
    let PipeVerifyInput {
        guid,
        is_capture,
        expected_premix,
        expected_postmix,
        mode_name,
        sink,
    } = input;
    let pipe_name = unique_pipe_name();
    let trace_file = sink.progress_file().map(|p| p.to_path_buf());
    // 清理上次被强杀残留的管道名，避免 APO Initialize 连接不存在的管道。
    clear_stale_test_pipe_name();
    let rx = start_pipe_servers(&pipe_name, &trace_file)?;
    write_test_pipe_name(&pipe_name)?;
    sink.emit(InstallProgressEvent::Test {
        mode: mode_name.to_string(),
        pipe: Some(pipe_name.clone()),
    });

    // 触发 audiodg 建图。慢设备上 COM 调用可能耗时 5–8s，不设触发级超时
    // （避免误杀）；触发线程 panic 时 recv 返回 Disconnected，按"无消息"继续。
    let (trigger_tx, trigger_rx) = mpsc::channel::<Result<(), String>>();
    let trigger_guid = guid.to_string();
    let trigger_trace = trace_file.clone();
    let trigger_thread = std::thread::spawn(move || {
        trace_emit(
            &trigger_trace,
            json!({"event": "trace", "step": "trigger_start"}),
        );
        let r = trigger_apo_load(&trigger_guid, is_capture);
        match &r {
            Ok(()) => trace_emit(
                &trigger_trace,
                json!({"event": "trace", "step": "trigger_ok"}),
            ),
            Err(e) => trace_emit(
                &trigger_trace,
                json!({"event": "trace", "step": "trigger_err", "err": e}),
            ),
        }
        let _ = trigger_tx.send(r);
    });
    trace_emit(
        &trace_file,
        json!({"event": "trace", "step": "trigger_spawned"}),
    );
    let _ = trigger_rx.recv();
    trace_emit(
        &trace_file,
        json!({"event": "trace", "step": "trigger_wait_done"}),
    );
    let _ = trigger_thread.join();

    // 收集上报直到全部预期阶段到齐或截止时间到达。
    trace_emit(
        &trace_file,
        json!({"event": "trace", "step": "collect_start"}),
    );
    let report = collect_reports(
        &rx,
        guid,
        is_capture,
        expected_premix,
        expected_postmix,
        &trace_file,
    );

    // 清理：删注册表值、关管道（服务端线程随之退出）。
    clear_test_pipe_name();
    // 主线程须避开 CloseHandle(pipe)：服务端线程正阻塞在 ConnectNamedPipe 上，
    // CloseHandle 会一直等该等待完成（导致主线程永久卡死，只能靠看门狗 abort）。
    // 进程在 main 返回时由系统回收所有句柄，这里直接放行即可；也不 join 服务端线程。
    trace_emit(
        &trace_file,
        json!({"event": "trace", "step": "cleanup_done"}),
    );
    Ok(report)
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
