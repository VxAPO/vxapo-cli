//! commands/status/render.rs — 设备列表与状态渲染

use vxapo_driver::{
    ChildApoKind, DeviceInfo, Flow, SlotValue, child_apo_key_exists, read_child_apo_guid,
};
use vxapo_protocol::{Device, DeviceKind, DeviceSlots};

use crate::i18n::{Lang, lang, tr};
use crate::knowledge::normalize_clsid;
use crate::mode::mode_str;

use super::slots::{detect_eapo_status, detect_lost_slot, is_capture_flow, slot_friendly};

/// 5 槽位展示名（与 driver `ApoSlot::ALL` 顺序一致）。
const SLOT_NAMES: [&str; 5] = ["LFX", "GFX", "SFX", "MFX", "EFX"];

/// 槽位值 → 展示标签（Guid 查友好名，空槽显示「-」）。
fn slot_label(value: &SlotValue) -> String {
    match value {
        SlotValue::Guid(g) => {
            let gs = format!("{g:?}");
            slot_friendly(&gs).unwrap_or(gs)
        }
        _ => "-".to_string(),
    }
}

/// 构造 `list --json` 的设备数组元素。
pub(super) fn build_device_json(
    devices: &[DeviceInfo],
    volume_map: &std::collections::HashMap<String, f32>,
) -> Vec<Device> {
    let mut out: Vec<Device> = Vec::with_capacity(devices.len());
    for (i, d) in devices.iter().enumerate() {
        let ep = d.endpoint.as_ref();
        let name = ep
            .map(|e| e.friendly_name.clone())
            .unwrap_or_else(|| "(未命名)".to_string());
        let guid = ep.map(|e| e.endpoint_guid.clone()).unwrap_or_default();
        let device_id = ep.map(|e| e.device_id.clone()).unwrap_or_default();
        let format = d.format.as_ref();
        let kind = match ep.map(|e| e.flow) {
            Some(Flow::Capture) => DeviceKind::Capture,
            _ => DeviceKind::Playback,
        };
        let mut slot_labels: [Option<String>; 5] = Default::default();
        for (idx, v) in d.slots.iter().enumerate() {
            if let SlotValue::Guid(g) = v {
                let gs = format!("{g:?}");
                slot_labels[idx] = Some(slot_friendly(&gs).unwrap_or_else(|| gs.clone()));
            }
        }
        out.push(Device {
            index: i as u32,
            name,
            guid: guid.clone(),
            device_id,
            connection: String::new(),
            installed_version: d.installed_version.clone(),
            install_mode: mode_str(d.install_mode).to_string(),
            slots: DeviceSlots::from_slice(slot_labels),
            sample_rate: format.map(|f| f.sample_rate),
            channels: format.map(|f| u32::from(f.channels)),
            bit_depth: format.map(|f| u32::from(f.bits_per_sample)),
            kind,
            volume: if guid.is_empty() {
                None
            } else {
                volume_map
                    .get(&normalize_clsid(&guid).to_ascii_uppercase())
                    .copied()
            },
            eapo: detect_eapo_status(&d.slots),
            lost_slot: if !guid.is_empty() && child_apo_key_exists(&guid) {
                detect_lost_slot(
                    &d.slots,
                    d.install_mode,
                    matches!(ep.map(|e| e.flow), Some(Flow::Capture)),
                )
            } else {
                None
            },
        });
    }
    out
}

/// 打印设备列表 + 槽位占用（含友好名与槽位失守标注）。
pub(super) fn print_list(devices: &[DeviceInfo]) {
    if devices.is_empty() {
        println!("{}", tr("（无音频端点）", "(no audio endpoints)"));
        return;
    }
    for (i, d) in devices.iter().enumerate() {
        let ep = d.endpoint.as_ref();
        let name = ep.map(|e| e.friendly_name.clone()).unwrap_or_else(|| {
            if lang() == Lang::En {
                "(unnamed)".to_string()
            } else {
                "(未命名)".to_string()
            }
        });
        let guid = ep.map(|e| e.endpoint_guid.clone()).unwrap_or_default();
        println!("[{i}] {name}");
        println!("     GUID: {guid}");
        if lang() == Lang::En {
            println!(
                "     Version: {}  Mode: {}",
                d.installed_version,
                mode_str(d.install_mode)
            );
        } else {
            println!(
                "     版本: {}  模式: {}",
                d.installed_version,
                mode_str(d.install_mode)
            );
        }
        // 5 槽位占用（友好名）
        for (s, val) in d.slots.iter().enumerate() {
            println!("     {}[{}]: {}", SLOT_NAMES[s], s, slot_label(val));
        }
        // EAPO 安装状态
        if let Some(eapo) = detect_eapo_status(&d.slots) {
            println!("     ▶ {eapo}");
        }
        // 槽位失守检测
        if !guid.is_empty()
            && child_apo_key_exists(&guid)
            && let Some(lost) = detect_lost_slot(
                &d.slots,
                d.install_mode,
                is_capture_flow(d.endpoint.as_ref().map(|e| e.flow)),
            )
        {
            if lang() == Lang::En {
                println!("     ⚠ Slot lost: {lost} has been taken over; reinstall required");
            } else {
                println!("     ⚠ 槽位失守：{lost} 已被接管，需重装（install）");
            }
        }
    }
}

/// 单设备状态详情（交互菜单 [s] 用）：只显示指定设备的槽位 + 子 APO 信息。
///
/// 与 `list_devices` 不同：本函数聚焦单个设备，并展示 childApo 信息区
/// （PreMixChild/PostMixChild，运行期委托给谁）。
pub(super) fn print_device_status(d: &DeviceInfo) {
    let ep = match d.endpoint.as_ref() {
        Some(ep) => ep,
        None => return,
    };
    println!("[{}]", ep.friendly_name);
    println!("  GUID: {}", ep.endpoint_guid);
    if lang() == Lang::En {
        println!(
            "  Version: {}  Mode: {}",
            d.installed_version,
            mode_str(d.install_mode)
        );
    } else {
        println!(
            "  版本: {}  模式: {}",
            d.installed_version,
            mode_str(d.install_mode)
        );
    }
    for (s, val) in d.slots.iter().enumerate() {
        println!("  {}[{}]: {}", SLOT_NAMES[s], s, slot_label(val));
    }
    if let Some(eapo) = detect_eapo_status(&d.slots) {
        println!("  ▶ {eapo}");
    }
    println!("  {}", tr("子 APO：", "Child APO:"));
    let child_pre = read_child_apo_guid(&ep.endpoint_guid, ChildApoKind::PreMix)
        .map(|g| slot_friendly(&format!("{g:?}")).unwrap_or_else(|| format!("{g:?}")))
        .unwrap_or_else(|| "-".to_string());
    let child_post = read_child_apo_guid(&ep.endpoint_guid, ChildApoKind::PostMix)
        .map(|g| slot_friendly(&format!("{g:?}")).unwrap_or_else(|| format!("{g:?}")))
        .unwrap_or_else(|| "-".to_string());
    println!("    PreMixChild: {child_pre}");
    println!("    PostMixChild: {child_post}");
    if child_apo_key_exists(&ep.endpoint_guid)
        && let Some(lost) =
            detect_lost_slot(&d.slots, d.install_mode, is_capture_flow(Some(ep.flow)))
    {
        if lang() == Lang::En {
            println!("  ⚠ Slot lost: {lost} has been taken over; reinstall required");
        } else {
            println!("  ⚠ 槽位失守：{lost} 已被接管，需重装（install）");
        }
    }
}
