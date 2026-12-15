//! CLI 命令层（CLI 引用规范 四/五：install/uninstall/config/status/snapshot）
//!
//! 分层：CLI 命令（参数解析）→ 本层辅助（resolve/snapshot）→ driver API（install 层唯一写入口）。
//! 约束：不触碰 pipeline/RT；不自行写注册表（经 driver Transaction）；config 写归 CLI。

use std::path::Path;

use vxapo_driver::{
    CLSID_VXAPO_POST_MIX, CLSID_VXAPO_PRE_MIX, ChildApoKind, DeviceInfo, InstallConfig,
    child_apo_key_exists, cleanup_orphan, device_config_path, enumerate_devices,
    find_endpoint_path, fix_config_acl, guid_to_string, install_endpoint, list_stale_installs,
    migrate_install, read_child_apo_guid, register_apo_with_path, snapshot_dir, uninstall_endpoint,
};

use vxapo_protocol::{
    CliOk, Device, DeviceKind, DeviceSlots, MigrationReport, StaleInstall, StaleMatchedBy,
    StaleTargetState,
};

use crate::i18n::{Lang, lang, tr};
use crate::verify::emit_phase;

/// 设备三元组（resolve_device 产物）。
pub struct DeviceRef {
    pub guid: String,
    pub name: String,
    pub connection: String,
}

/// 解析 `<device>`：GUID（规范形式）或枚举序号 → (guid, name, connection)。
pub fn resolve_device(device_ref: &str) -> Result<DeviceRef, String> {
    let devices = enumerate_devices().map_err(|e| {
        if lang() == Lang::En {
            format!("Failed to enumerate devices: {e}")
        } else {
            format!("枚举设备失败：{e}")
        }
    })?;
    resolve_device_in(device_ref, &devices)
}

/// 严格 GUID 格式校验：`{8-4-4-4-12}` 十六进制（花括号包裹，长度 38）。
pub(crate) fn is_valid_guid(s: &str) -> bool {
    let bytes = s.as_bytes();
    if bytes.len() != 38 || bytes[0] != b'{' || bytes[37] != b'}' {
        return false;
    }
    let inner = &s[1..37];
    let groups = [8usize, 4, 4, 4, 12];
    let mut idx = 0usize;
    for (gi, len) in groups.iter().enumerate() {
        if gi > 0 {
            if inner.as_bytes().get(idx) != Some(&b'-') {
                return false;
            }
            idx += 1;
        }
        let end = idx + len;
        let Some(part) = inner.get(idx..end) else {
            return false;
        };
        if !part.bytes().all(|b| b.is_ascii_hexdigit()) {
            return false;
        }
        idx = end;
    }
    idx == inner.len()
}

/// [`resolve_device`] 的复用版：接受调用方已枚举的设备列表。
///
/// `show_device_status` / `preview_install` 等随后本来就要全量枚举的调用方，
/// 传入同一份列表即可避免 resolve 阶段的第二次全量枚举。
pub fn resolve_device_in(device_ref: &str, devices: &[DeviceInfo]) -> Result<DeviceRef, String> {
    if device_ref.starts_with('{') {
        let guid = device_ref.to_owned();
        if !is_valid_guid(&guid) {
            if lang() == Lang::En {
                return Err(format!(
                    "Invalid GUID: <{device_ref}> (expected {{XXXXXXXX-XXXX-XXXX-XXXX-XXXXXXXXXXXX}})"
                ));
            } else {
                return Err(format!(
                    "无效 GUID：<{device_ref}>（应为 {{XXXXXXXX-XXXX-XXXX-XXXX-XXXXXXXXXXXX}}）"
                ));
            }
        }
        let name = devices
            .iter()
            .find(|d| {
                d.endpoint
                    .as_ref()
                    .map(|e| e.endpoint_guid.eq_ignore_ascii_case(&guid))
                    .unwrap_or(false)
            })
            .and_then(|d| d.endpoint.as_ref())
            .map(|e| e.friendly_name.clone())
            .unwrap_or_default();
        let connection = String::new();
        return Ok(DeviceRef {
            guid,
            name,
            connection,
        });
    }
    // 数字序号
    if let Ok(idx) = device_ref.parse::<usize>() {
        let d = devices.get(idx).ok_or_else(|| {
            if lang() == Lang::En {
                format!(
                    "Enumeration index out of range: <{device_ref}> (0..{})",
                    devices.len().saturating_sub(1)
                )
            } else {
                format!(
                    "枚举序号越界：<{device_ref}>（0..{}）",
                    devices.len().saturating_sub(1)
                )
            }
        })?;
        let ep = d.endpoint.as_ref().ok_or_else(|| {
            if lang() == Lang::En {
                "Device missing endpoint info".to_string()
            } else {
                "设备缺端点信息".to_string()
            }
        })?;
        return Ok(DeviceRef {
            guid: ep.endpoint_guid.clone(),
            name: ep.friendly_name.clone(),
            connection: String::new(),
        });
    }
    if lang() == Lang::En {
        Err(format!(
            "Unknown device: <{device_ref}> (use list to see indices, or use {{GUID}})"
        ))
    } else {
        Err(format!(
            "未知设备：<{device_ref}>（可用 list 查看序号，或用 {{GUID}} 形式）"
        ))
    }
}

/// 端点是否采集设备：以 driver 枚举的 `EndpointInfo.flow` 为准。
pub(crate) fn is_capture_endpoint(guid: &str) -> bool {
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
        .map(|flow| matches!(flow, vxapo_driver::Flow::Capture))
        .unwrap_or(false)
}

/// 按端点 GUID 自动探测安装模式（交互菜单展示用）。
pub(crate) fn detect_install_mode(guid: &str) -> vxapo_driver::InstallMode {
    vxapo_driver::detect_mode_for_guid(guid)
}

/// 按 GUID 在枚举列表中找设备（与 resolve 共用同一份列表的配对查找）。
pub fn find_device_by_guid<'a>(
    devices: &'a [DeviceInfo],
    guid: &str,
) -> Result<&'a DeviceInfo, String> {
    devices
        .iter()
        .find(|d| {
            d.endpoint
                .as_ref()
                .map(|e| e.endpoint_guid.eq_ignore_ascii_case(guid))
                .unwrap_or(false)
        })
        .ok_or_else(|| {
            if lang() == Lang::En {
                "Device not in enumeration list".to_string()
            } else {
                "设备不在枚举列表".to_string()
            }
        })
}

/// 管理员检查（install/uninstall 需 HKLM 写权限）。
///
/// 真实写验证：create 探测键后**写入一个值**再删除。仅 create/open 成功不足以证明写权限
/// （键已存在时无写权限的用户也可能打开成功，导致 install 阶段才报 0x80070005）。
pub fn require_admin() -> Result<(), String> {
    let root = windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;
    let probe_ok = match vxapo_driver::RegKey::create(root, ADMIN_PROBE_KEY) {
        Ok(key) => {
            // 写入探测值：有 HKLM 写权限才成功。
            let ok = key.write_sz("CLIProbe", "1").is_ok();
            let _ = key.delete_value("CLIProbe");
            drop(key);
            // delete_sub_key 是相对句柄语义：打开父键后传相对子键名。
            let _ = vxapo_driver::RegKey::open(root, ADMIN_PROBE_PARENT)
                .and_then(|k| k.delete_sub_key("CLIProbe"));
            ok
        }
        Err(_) => false,
    };
    if probe_ok {
        Ok(())
    } else if lang() == Lang::En {
        Err(
            "Administrator privileges required (write to HKLM). Please run CLI as Administrator."
                .to_string(),
        )
    } else {
        Err(
            "需要管理员权限（写入 HKLM）。请以管理员身份运行 CLI（右键→以管理员身份运行）。"
                .to_string(),
        )
    }
}

/// 管理员写探测键与父键（`SOFTWARE\VxAPO\CLIProbe` 在探测后删除）。
pub(crate) const ADMIN_PROBE_PARENT: &str = r"SOFTWARE\VxAPO";
pub(crate) const ADMIN_PROBE_KEY: &str = r"SOFTWARE\VxAPO\CLIProbe";

// per-device config 路径与快照目录由 driver 提供（`device_config_path` / `snapshot_dir`），
// 保证 CLI 与 APO（audiodg，服务账户 LOCAL SERVICE + Audiosrv 服务 SID）读同一份
// `C:\ProgramData\VxAPO\...` 布局。

// ── 子模块（注册 / 状态 / 安装 / 卸载 / 配置转换 / 快照）──────────────────

mod convert;
mod effects;
mod install;
mod register;
mod snapshot;
mod status;
mod uninstall;

pub(crate) use convert::config_show_impl;
pub use convert::{config_convert, config_set, config_show};
pub use effects::effects_schema;
pub use install::{
    install, preview_install, stale_cleanup, stale_fix_acl, stale_list, stale_migrate,
};
pub use register::register;
pub use snapshot::{snapshot_device, snapshot_diff, snapshot_diff_json, snapshot_restore};
pub use status::{list_devices, show_device_status};
pub use uninstall::uninstall;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_guid_format_accepts_braced_hex() {
        assert!(is_valid_guid("{00000000-0000-0000-0000-000000000000}"));
        assert!(is_valid_guid("{41C34613-6E8D-4A8F-9D1C-2B3E4F5A6B7C}"));
        assert!(is_valid_guid("{41c34613-6e8d-4a8f-9d1c-2b3e4f5a6b7c}"));
    }

    #[test]
    fn invalid_guid_rejects_bad_shape_and_traversal() {
        for bad in [
            "",
            "41C34613-6E8D-4A8F-9D1C-2B3E4F5A6B7C",
            "{41C34613-6E8D-4A8F-9D1C-2B3E4F5A6B7",
            "{41C34613-6E8D-4A8F-9D1C-2B3E4F5A6B7C",
            "{41C34613-6E8D-4A8F-9D1C-2B3E4F5A6B7G}",
            "{..\\..\\..\\..\\..\\..\\..\\..\\x}",
            "{41C34613/6E8D-4A8F-9D1C-2B3E4F5A6B7C}",
            "{41C34613-6E8D-4A8F-9D1C-2B3E4F5A6B7C}x",
        ] {
            assert!(!is_valid_guid(bad), "应拒绝：{bad}");
        }
    }

    #[test]
    fn resolve_device_rejects_malformed_guid_before_path_use() {
        let err = resolve_device_in("{41C34613-6E8D-4A8F-9D1C-2B3E4F5A6B7G}", &[])
            .err()
            .unwrap();
        assert!(err.contains("无效 GUID"), "{err}");
        let err = resolve_device_in("{..\\..\\..\\..\\..\\..\\..\\..\\x}", &[])
            .err()
            .unwrap();
        assert!(err.contains("无效 GUID"), "{err}");
    }

    #[test]
    fn resolve_device_rejects_out_of_range_index() {
        let err = resolve_device_in("5", &[]).err().unwrap();
        assert!(err.contains("越界"), "{err}");
    }
}
