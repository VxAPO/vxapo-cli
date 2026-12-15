//! verify/pipe.rs — 命名管道服务端与消息收集循环

use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde_json::json;
use windows::Win32::Foundation::{HANDLE, HLOCAL, INVALID_HANDLE_VALUE, LocalFree};
use windows::Win32::Security::Authorization::ConvertStringSecurityDescriptorToSecurityDescriptorW;
use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows::Win32::Storage::FileSystem::{PIPE_ACCESS_INBOUND, ReadFile};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_MESSAGE,
    PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_MESSAGE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
};
use windows::core::HSTRING;

use super::events::trace_emit;
use super::pipe_reg::pipe_create_error;
use super::score::{PipeReport, parse_pipe_message, report_complete};

/// 管道服务端实例数：同一端点可能同时有 premix/postmix 等多个 APO 实例上报，
/// 多实例避免 ERROR_PIPE_BUSY(231) 导致漏收消息。
const PIPE_INSTANCES: u32 = 8;
/// 管道收集窗口（秒）：按截止时间收集，收到全部预期阶段可提前结束。
const PIPE_WAIT_SECS: u64 = 2;

/// 管道服务端句柄的线程移交包装。
///
/// `HANDLE` 语义上可跨线程使用（内核对象不绑定线程），但 windows-rs 未为其实现 `Send`，
/// 也不该为此实现（全局放开会掩盖真正的多线程误用），故只在验证管道这一处显式包装。
struct SendHandle(HANDLE);

impl SendHandle {
    /// 取出裸句柄（仅在本线程内使用）。
    ///
    /// 必须经方法取值：闭包对 `server_handle.0` 这种字段访问会触发 edition 2021 的
    /// 精确捕获，只捕获裸指针字段（非 Send），反而绕过外层包装。
    fn get(&self) -> HANDLE {
        self.0
    }
}

// SAFETY: `HANDLE` 只是内核对象的不透明值，`ConnectNamedPipe` / `ReadFile` /
// `DisconnectNamedPipe` 均可在任意线程调用；每个句柄只移交给一个服务端线程，
// 不存在跨线程别名访问。
unsafe impl Send for SendHandle {}

/// 创建命名管道服务端（DACL：SYSTEM + Administrators + Everyone）。
///
/// 实测 audiodg 的访问身份对不上 SYSTEM/Administrators ACE（CreateFileW 报
/// ERROR_ACCESS_DENIED=5），EAPO 的验证管道同样允许 Everyone；验证管道名带随机后缀、
/// 仅存活数秒，放开 Everyone 可写是安全的。
fn create_pipe_servers(full_path: &str, count: u32) -> Result<Vec<HANDLE>, String> {
    // SAFETY: 无前置条件；SD 由 LocalFree 回收。
    let mut sd = PSECURITY_DESCRIPTOR(std::ptr::null_mut());
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            &HSTRING::from("D:(A;;GA;;;SY)(A;;GA;;;BA)(A;;GA;;;WD)"),
            1,
            &mut sd,
            None,
        )
    }
    .map_err(|e| format!("安全描述符转换失败：{e}"))?;

    let sa = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: sd.0,
        bInheritHandle: false.into(),
    };

    let mut handles = Vec::with_capacity(count as usize);
    for _ in 0..count {
        // SAFETY: full_path 为合法管道名；sa 持有有效 SD。
        let handle = unsafe {
            CreateNamedPipeW(
                &HSTRING::from(full_path),
                PIPE_ACCESS_INBOUND,
                PIPE_TYPE_MESSAGE | PIPE_READMODE_MESSAGE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                PIPE_UNLIMITED_INSTANCES,
                0,
                4096,
                0,
                Some(&sa),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            // 部分失败：已创建的实例由进程退出统一回收（线程阻塞在
            // ConnectNamedPipe，主线程 CloseHandle 会等死，故不逐个关闭）。
            return Err(pipe_create_error());
        }
        handles.push(handle);
    }
    // SD 生命周期到此结束（CreateNamedPipeW 已复制）。
    unsafe {
        let _ = LocalFree(Some(HLOCAL(sd.0)));
    }
    Ok(handles)
}

/// 创建管道服务端并启动接受线程；返回消息接收端。
pub(crate) fn start_pipe_servers(
    pipe_name: &str,
    trace_file: &Option<PathBuf>,
) -> Result<mpsc::Receiver<String>, String> {
    let full_path = format!(r"\\.\pipe\{pipe_name}");
    let handles = create_pipe_servers(&full_path, PIPE_INSTANCES)?;
    let (tx, rx) = mpsc::channel::<String>();
    for handle in handles {
        let server_handle = SendHandle(handle);
        let server_trace = trace_file.clone();
        let tx = tx.clone();
        std::thread::spawn(move || {
            let server_handle = server_handle.get();
            let mut buf: Vec<u8> = Vec::new();
            let mut chunk = [0u8; 512];
            loop {
                let connected = unsafe { ConnectNamedPipe(server_handle, None) };
                if connected.is_err() {
                    // ERROR_PIPE_CONNECTED=535：客户端在 Connect 前已连上，视为成功。
                    let code = std::io::Error::last_os_error().raw_os_error().unwrap_or(0) as u32;
                    if code != 535 {
                        trace_emit(
                            &server_trace,
                            json!({"event":"trace","step":"server_exit","err":code}),
                        );
                        break;
                    }
                }
                buf.clear();
                loop {
                    let mut read = 0u32;
                    if unsafe { ReadFile(server_handle, Some(&mut chunk), Some(&mut read), None) }
                        .is_err()
                    {
                        break;
                    }
                    if read == 0 {
                        break;
                    }
                    buf.extend_from_slice(&chunk[..read as usize]);
                    while let Some(pos) = buf.iter().position(|&b| b == b'\n') {
                        let line: Vec<u8> = buf.drain(..=pos).collect();
                        let s = String::from_utf8_lossy(&line).trim().to_string();
                        if !s.is_empty() {
                            trace_emit(
                                &server_trace,
                                json!({"event":"trace","step":"server_msg","line":s}),
                            );
                            let _ = tx.send(s);
                        }
                    }
                }
                let _ = unsafe { DisconnectNamedPipe(server_handle) };
            }
        });
    }
    trace_emit(
        trace_file,
        json!({"event": "trace", "step": "server_spawned"}),
    );
    Ok(rx)
}

/// 按截止时间收集管道上报：`Timeout` 继续等，`Disconnected` 才退出；
/// 收齐全部预期阶段可提前结束。
pub(crate) fn collect_reports(
    rx: &mpsc::Receiver<String>,
    device_guid: &str,
    is_capture: bool,
    expected_premix: bool,
    expected_postmix: bool,
    trace_file: &Option<PathBuf>,
) -> PipeReport {
    let deadline = Instant::now() + Duration::from_secs(PIPE_WAIT_SECS);
    let mut report = PipeReport::default();
    while let Some(remaining) = deadline.checked_duration_since(Instant::now()) {
        match rx.recv_timeout(remaining) {
            Ok(line) => {
                trace_emit(
                    trace_file,
                    json!({"event":"trace","step":"pipe_msg","line":line}),
                );
                parse_pipe_message(&line, Some(device_guid), &mut report);
                if report_complete(&report, is_capture, expected_premix, expected_postmix) {
                    break;
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    trace_emit(
        trace_file,
        json!({"event":"trace","step":"collect_done", "messages": report.messages}),
    );
    report
}

#[cfg(test)]
mod tests {
    use super::*;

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
