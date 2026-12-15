//! verify/events.rs — 验证事件输出（stdout + progress 文件统一追加）

use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde_json::json;

use vxapo_protocol::InstallProgressEvent;

/// 事件输出：stdout 一行 + progress 文件追加一行。
pub(crate) struct EventSink<'a> {
    progress_file: Option<&'a Path>,
}

impl<'a> EventSink<'a> {
    pub(crate) fn new(progress_file: Option<&'a Path>) -> Self {
        Self { progress_file }
    }

    pub(crate) fn progress_file(&self) -> Option<&'a Path> {
        self.progress_file
    }

    /// 发送进度事件（stdout + progress 文件各一行）。事件类型见 `vxapo_protocol`；
    /// 诊断用的 `trace` 事件直接传 `json!` 值。
    pub(crate) fn emit(&mut self, event: impl serde::Serialize) {
        let line = serialize_event(&event);
        println!("{line}");
        append_progress(self.progress_file, &line);
    }
}

/// 序列化单条事件；失败时回退为带转义的 error 事件（保持每行合法 JSON）。
fn serialize_event(event: &impl serde::Serialize) -> String {
    match serde_json::to_string(event) {
        Ok(line) => line,
        Err(e) => json!({ "event": "error", "error": e.to_string() }).to_string(),
    }
}

/// 追加一行到 progress 文件（不存在则创建，失败静默）。
pub(crate) fn append_progress(progress_file: Option<&Path>, line: &str) {
    if let Some(p) = progress_file
        && let Ok(mut f) = OpenOptions::new().create(true).append(true).open(p)
    {
        let _ = writeln!(f, "{line}");
        let _ = f.flush();
    }
}

/// 阶段进度事件（pre-verify 步骤也上报，便于定位卡点）。
/// stdout 始终输出；progress 文件存在时同时追加。
pub(crate) fn emit_phase(progress_file: Option<&Path>, name: &str) {
    let line = serialize_event(&InstallProgressEvent::Phase {
        name: name.to_string(),
    });
    println!("{line}");
    append_progress(progress_file, &line);
}

/// 步骤追踪（调试卡点）：与事件同写到 progress 文件 + stdout，App 忽略该事件类型。
pub(crate) fn trace_emit(progress_file: &Option<PathBuf>, event: serde_json::Value) {
    let line = event.to_string();
    println!("{line}");
    append_progress(progress_file.as_deref(), &line);
}
