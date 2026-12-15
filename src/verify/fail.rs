//! verify/fail.rs — 验证统一失败路径：按条件回滚、确保音频服务运行并上报失败

use vxapo_driver::InstallMode;
use vxapo_protocol::InstallProgressEvent;

use crate::commands::DeviceRef;
use crate::mode::mode_str;

use super::START_TIMEOUT_SECS;
use super::events::{EventSink, append_progress};
use super::rollback::rollback_install;
use super::watchdog::should_rollback;

/// 统一失败路径：按条件回滚、确保音频服务运行、发 `Complete{success:false}`，再返回错误。
#[allow(clippy::too_many_arguments)]
pub(super) fn fail_verify(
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
