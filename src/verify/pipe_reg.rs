//! verify/pipe_reg.rs — 验证管道名注册表值读写（HKLM\SOFTWARE\VxAPO\DeviceTestPipeName）

use vxapo_driver::{DEVICE_TEST_PIPE_VALUE, RegKey, VXAPO_REG_ROOT};
use windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;

use crate::i18n::tr;

/// 写入 DeviceTestPipeName（HKLM\SOFTWARE\VxAPO）。
pub(crate) fn write_test_pipe_name(name: &str) -> Result<(), String> {
    let key = RegKey::create(HKEY_LOCAL_MACHINE, VXAPO_REG_ROOT)
        .map_err(|e| format!("打开 VxAPO 注册表键失败：{e}"))?;
    key.write_sz(DEVICE_TEST_PIPE_VALUE, name)
        .map_err(|e| format!("写入 {DEVICE_TEST_PIPE_VALUE} 失败：{e}"))
}

/// 清理 DeviceTestPipeName（幂等，不存在不算错误）。
pub(crate) fn clear_test_pipe_name() {
    if let Ok(key) = RegKey::open(HKEY_LOCAL_MACHINE, VXAPO_REG_ROOT) {
        let _ = key.delete_value(DEVICE_TEST_PIPE_VALUE);
    }
}

/// 启动验证前清理上次被强杀残留的管道名（避免 APO Initialize 连接不存在的管道）。
pub(crate) fn clear_stale_test_pipe_name() {
    clear_test_pipe_name();
}

/// 生成带随机后缀的验证管道名（避免并发验证互相抢实例、本机进程猜测固定名）。
pub(crate) fn unique_pipe_name() -> String {
    let pid = std::process::id();
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("VxAPODeviceTest_{pid}_{nanos}")
}

/// 仅用于错误消息的语言辅助（保持与既有文案一致）。
pub(crate) fn pipe_create_error() -> String {
    tr("创建验证管道失败", "Failed to create verification pipe").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pipe_registry_location_matches_driver_facade() {
        assert_eq!(VXAPO_REG_ROOT, r"SOFTWARE\VxAPO");
        assert_eq!(DEVICE_TEST_PIPE_VALUE, "DeviceTestPipeName");
    }

    #[test]
    fn unique_pipe_name_contains_pid_and_is_unique() {
        let a = unique_pipe_name();
        let b = unique_pipe_name();
        assert!(a.starts_with("VxAPODeviceTest_"), "{a}");
        assert!(a.contains(&std::process::id().to_string()), "{a}");
        assert_ne!(a, b);
    }
}
