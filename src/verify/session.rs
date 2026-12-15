//! verify/session.rs — 单模式管道验证（建管道 → 触发 → 收集 → 清理）

use std::sync::mpsc;

use serde_json::json;

use vxapo_protocol::InstallProgressEvent;

use super::events::{EventSink, trace_emit};
use super::pipe::{collect_reports, start_pipe_servers};
use super::pipe_reg::{
    clear_stale_test_pipe_name, clear_test_pipe_name, unique_pipe_name, write_test_pipe_name,
};
use super::score::PipeReport;
use super::trigger::trigger_apo_load;

/// 单模式管道验证输入。
pub(super) struct PipeVerifyInput<'a, 'b> {
    pub(super) guid: &'a str,
    pub(super) is_capture: bool,
    pub(super) expected_premix: bool,
    pub(super) expected_postmix: bool,
    pub(super) mode_name: &'a str,
    pub(super) sink: &'b mut EventSink<'a>,
}

/// 单模式管道验证：建管道 → 写注册表 → 触发 APO 加载 → 收集上报 → 清理。
pub(super) fn run_pipe_verify(input: PipeVerifyInput<'_, '_>) -> Result<PipeReport, String> {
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
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    #[test]
    fn collect_keeps_waiting_across_idle_gaps_over_200ms() {
        let (tx, rx) = mpsc::channel::<String>();
        let trace: Option<PathBuf> = None;
        let producer = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(250));
            let _ = tx
                .send(r#"{"deviceGuid":"{A}","stage":"premix","phase":"initialize"}"#.to_string());
            std::thread::sleep(Duration::from_millis(250));
            let _ = tx
                .send(r#"{"deviceGuid":"{A}","stage":"postmix","phase":"initialize"}"#.to_string());
            std::thread::sleep(Duration::from_millis(250));
            let _ = tx
                .send(r#"{"deviceGuid":"{A}","stage":"postmix","phase":"child_apo"}"#.to_string());
        });
        // 期望子 APO 时收齐 child_apo 才提前结束，三条约 750ms 的消息都应收到。
        let report = collect_reports(&rx, "{A}", false, true, true, &trace);
        producer.join().unwrap();
        assert!(report.premix_init, "应跨过 200ms 空窗收到首条");
        assert!(report.postmix_init);
        assert!(report.child_postmix);
        assert_eq!(report.messages, 3);
    }

    #[test]
    fn collect_ignores_messages_for_other_devices() {
        let (tx, rx) = mpsc::channel::<String>();
        let trace: Option<PathBuf> = None;
        let producer = std::thread::spawn(move || {
            let _ = tx.send(
                r#"{"deviceGuid":"{OTHER}","stage":"premix","phase":"initialize"}"#.to_string(),
            );
            let _ = tx
                .send(r#"{"deviceGuid":"{A}","stage":"premix","phase":"initialize"}"#.to_string());
        });
        let report = collect_reports(&rx, "{A}", true, false, false, &trace);
        producer.join().unwrap();
        assert!(report.premix_init);
        assert_eq!(report.messages, 1);
    }

    #[test]
    fn collect_exits_when_channel_disconnects() {
        let (tx, rx) = mpsc::channel::<String>();
        drop(tx);
        let trace: Option<PathBuf> = None;
        let started = Instant::now();
        let report = collect_reports(&rx, "{A}", false, false, false, &trace);
        assert_eq!(report.messages, 0);
        assert!(started.elapsed() < Duration::from_millis(500));
    }
}
