//! commands/device.rs — 设备解析（GUID / 枚举序号）与端点流向查询

use vxapo_driver::{DeviceInfo, Flow, InstallMode, detect_mode_for_guid, enumerate_devices};

use crate::i18n::{Lang, lang};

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
        .map(|flow| matches!(flow, Flow::Capture))
        .unwrap_or(false)
}

/// 按端点 GUID 自动探测安装模式（交互菜单展示用）。
pub(crate) fn detect_install_mode(guid: &str) -> InstallMode {
    detect_mode_for_guid(guid)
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
