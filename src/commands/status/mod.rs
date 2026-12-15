//! commands/status/mod.rs — 设备列表/状态渲染与槽位诊断

mod render;
mod slots;
mod volume;

use vxapo_driver::{DeviceInfo, enumerate_devices};

use crate::i18n::{Lang, lang};

use super::device::{find_device_by_guid, resolve_device_in};
use render::{build_device_json, print_device_status, print_list};
use volume::endpoint_volume_map;

pub(super) use slots::slot_friendly;

fn enumerate_or_err() -> Result<Vec<DeviceInfo>, String> {
    enumerate_devices().map_err(|e| {
        if lang() == Lang::En {
            format!("Failed to enumerate devices: {e}")
        } else {
            format!("枚举设备失败：{e}")
        }
    })
}

/// 单设备状态详情（交互菜单 [s] 用）。
pub fn show_device_status(device_ref: &str) -> Result<(), String> {
    // 单次全量枚举：resolve（可能按序号定位）与配对查找共用同一份列表。
    let devices = enumerate_or_err()?;
    let dev = resolve_device_in(device_ref, &devices)?;
    let d = find_device_by_guid(&devices, &dev.guid)?;
    if d.endpoint.is_none() {
        return Err(if lang() == Lang::En {
            "Device not in enumeration list".to_string()
        } else {
            "设备不在枚举列表".to_string()
        });
    }
    print_device_status(d);
    Ok(())
}

/// 打印设备列表 + 槽位占用（含友好名与槽位失守标注）。
pub fn list_devices(json: bool) -> Result<(), String> {
    let devices = enumerate_or_err()?;
    if json {
        // 输出契约见 `vxapo_protocol::Device`（App 侧类型由同一 crate 生成）。
        // 格式与流向一律取自 driver 枚举：`DeviceInfo.format` + `EndpointInfo.flow`。
        // 两条路径的口径对齐由 driver `format.rs` 的解析单测锁定。
        let volume_map = endpoint_volume_map();
        let out = build_device_json(&devices, &volume_map);
        println!(
            "{}",
            serde_json::to_string(&out).map_err(|e| e.to_string())?
        );
        return Ok(());
    }
    print_list(&devices);
    Ok(())
}
