//! commands/status.rs — 设备列表/状态渲染与槽位诊断

use super::*;
use crate::knowledge::{
    EAPO_POST_MIX_CLSID, EAPO_PRE_MIX_CLSID, KNOWN_APO_CLSIDS_NORMALIZED, normalize_clsid,
};

/// 单设备状态详情（交互菜单 [s] 用）：只显示指定设备的槽位 + 子 APO 信息。
///
/// 与 `list_devices` 不同：本函数聚焦单个设备，并展示 childApo 信息区
/// （PreMixChild/PostMixChild，运行期委托给谁）。
pub fn show_device_status(device_ref: &str) -> Result<(), String> {
    // 单次全量枚举：resolve（可能按序号定位）与配对查找共用同一份列表。
    let devices = enumerate_devices().map_err(|e| {
        if lang() == Lang::En {
            format!("Failed to enumerate devices: {e}")
        } else {
            format!("枚举设备失败：{e}")
        }
    })?;
    let dev = resolve_device_in(device_ref, &devices)?;
    let d = find_device_by_guid(&devices, &dev.guid)?;
    // `find_device_by_guid` 谓词已要求 endpoint 存在；这里仍用 `let-else` 兜底而不是 unwrap。
    let Some(ep) = d.endpoint.as_ref() else {
        return Err(if lang() == Lang::En {
            "Device not in enumeration list".to_string()
        } else {
            "设备不在枚举列表".to_string()
        });
    };
    println!("[{}]", ep.friendly_name);
    println!("  GUID: {}", ep.endpoint_guid);
    if lang() == Lang::En {
        println!(
            "  Version: {}  Mode: {:?}",
            d.installed_version, d.install_mode
        );
    } else {
        println!(
            "  版本: {}  模式: {:?}",
            d.installed_version, d.install_mode
        );
    }
    // 5 槽位占用（友好名）
    let slot_names = ["LFX", "GFX", "SFX", "MFX", "EFX"];
    for (s, val) in d.slots.iter().enumerate() {
        let label = match val {
            vxapo_driver::SlotValue::Guid(g) => {
                let gs = format!("{g:?}");
                slot_friendly(&gs).unwrap_or_else(|| gs.clone())
            }
            _ => "-".to_string(),
        };
        println!("  {}[{}]: {label}", slot_names[s], s);
    }
    // EAPO 状态
    if let Some(eapo) = detect_eapo_status(&d.slots) {
        println!("  ▶ {eapo}");
    }
    // childApo 信息区
    println!("  {}", tr("子 APO：", "Child APO:"));
    let child_pre = read_child_apo_guid(&ep.endpoint_guid, ChildApoKind::PreMix)
        .map(|g| slot_friendly(&format!("{g:?}")).unwrap_or_else(|| format!("{g:?}")))
        .unwrap_or_else(|| "-".to_string());
    let child_post = read_child_apo_guid(&ep.endpoint_guid, ChildApoKind::PostMix)
        .map(|g| slot_friendly(&format!("{g:?}")).unwrap_or_else(|| format!("{g:?}")))
        .unwrap_or_else(|| "-".to_string());
    println!("    PreMixChild: {child_pre}");
    println!("    PostMixChild: {child_post}");
    // 槽位失守检测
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
    Ok(())
}

/// 查询全部活动端点的主音量（端点 GUID 大写无花括号 → 0.0–1.0）。
///
/// **为什么自起 COM 枚举而不走 driver**：driver facade 只暴露设备/槽位/安装状态，
/// 没有端点音量查询接口；这里按端点 GUID 直接问 `IAudioEndpointVolume`，
/// 仅供 `list --json` 的展示字段，不参与安装/卸载写路径。
///
/// **一次建表**：COM 初始化一次、每流枚举一次、每端点 Activate 一次，
/// 省去 N 台设备 = N 次 COM 初始化 + N×M 次 GetId 字符串转换（`list --json`
/// 的耗时大头）。首个命中的流优先（Render 先于 Capture）。
pub(super) fn endpoint_volume_map() -> std::collections::HashMap<String, f32> {
    use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
    use windows::Win32::Media::Audio::{
        DEVICE_STATE_ACTIVE, EDataFlow, IMMDeviceEnumerator, MMDeviceEnumerator,
    };
    use windows::Win32::System::Com::{
        CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
    };

    let mut map = std::collections::HashMap::new();
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let enumerator: IMMDeviceEnumerator =
            match CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) {
                Ok(e) => e,
                Err(_) => return map,
            };
        for flow in [EDataFlow(0), EDataFlow(1)] {
            let Ok(collection) = enumerator.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE) else {
                continue;
            };
            let Ok(count) = collection.GetCount() else {
                continue;
            };
            for i in 0..count {
                let Ok(device) = collection.Item(i) else {
                    continue;
                };
                let Ok(id) = device.GetId() else {
                    continue;
                };
                // 端点 ID 形如 `{0.0.0.00000000}.{endpoint-guid}`；末段即端点 GUID。
                let id_str = id.to_string().unwrap_or_default();
                let Some(guid_part) = id_str.rsplit('.').next() else {
                    continue;
                };
                let key = normalize_clsid(guid_part).to_ascii_uppercase();
                if map.contains_key(&key) {
                    continue; // 首个命中的流优先。
                }
                let volume: Option<IAudioEndpointVolume> =
                    device.Activate(CLSCTX_ALL, Some(std::ptr::null())).ok();
                if let Some(vol) = volume.and_then(|v| v.GetMasterVolumeLevelScalar().ok()) {
                    map.insert(key, vol);
                }
            }
        }
    }
    map
}

/// 打印设备列表 + 槽位占用（含友好名与槽位失守标注）。
pub fn list_devices(json: bool) -> Result<(), String> {
    let devices = enumerate_devices().map_err(|e| {
        if lang() == Lang::En {
            format!("Failed to enumerate devices: {e}")
        } else {
            format!("枚举设备失败：{e}")
        }
    })?;
    if json {
        // 输出契约见 `vxapo_protocol::Device`（App 侧类型由同一 crate 生成）。
        // 格式与流向一律取自 driver 枚举：`DeviceInfo.format` + `EndpointInfo.flow`。
        // 两条路径的口径对齐由 driver `format.rs` 的解析单测锁定。
        let volume_map = endpoint_volume_map();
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
                Some(vxapo_driver::Flow::Capture) => DeviceKind::Capture,
                _ => DeviceKind::Playback,
            };
            let mut slot_labels: [Option<String>; 5] = Default::default();
            for (idx, v) in d.slots.iter().enumerate() {
                if let vxapo_driver::SlotValue::Guid(g) = v {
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
                install_mode: crate::mode::mode_str(d.install_mode).to_string(),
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
                        matches!(ep.map(|e| e.flow), Some(vxapo_driver::Flow::Capture)),
                    )
                } else {
                    None
                },
            });
        }
        println!(
            "{}",
            serde_json::to_string(&out).map_err(|e| e.to_string())?
        );
        return Ok(());
    }
    if devices.is_empty() {
        println!("{}", tr("（无音频端点）", "(no audio endpoints)"));
        return Ok(());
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
                "     Version: {}  Mode: {:?}",
                d.installed_version, d.install_mode
            );
        } else {
            println!(
                "     版本: {}  模式: {:?}",
                d.installed_version, d.install_mode
            );
        }
        // 5 槽位占用（友好名）
        let slot_names = ["LFX", "GFX", "SFX", "MFX", "EFX"];
        for (s, val) in d.slots.iter().enumerate() {
            let label = match val {
                vxapo_driver::SlotValue::Guid(g) => {
                    let gs = format!("{g:?}");
                    slot_friendly(&gs).unwrap_or_else(|| gs.clone())
                }
                _ => "-".to_string(),
            };
            let sname = slot_names[s];
            println!("     {}[{}]: {label}", sname, s);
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
    Ok(())
}

/// 端点流向是否采集（缺端点信息按播放处理）。
fn is_capture_flow(flow: Option<vxapo_driver::Flow>) -> bool {
    matches!(flow, Some(vxapo_driver::Flow::Capture))
}

/// 槽位值展示：Guid 查友好名，空槽显示「空」。
fn slot_display(value: &vxapo_driver::SlotValue) -> String {
    match value {
        vxapo_driver::SlotValue::Guid(g) => {
            let gs = format!("{g:?}");
            slot_friendly(&gs).unwrap_or(gs)
        }
        vxapo_driver::SlotValue::NoValue | vxapo_driver::SlotValue::NoKey => {
            tr("空", "empty").to_string()
        }
    }
}

/// 检测安装模式槽位是否失守；采集设备只装 PreMix，PostMix 不参与判定。
pub(super) fn detect_lost_slot(
    slots: &[vxapo_driver::SlotValue; 5],
    mode: vxapo_driver::InstallMode,
    is_capture: bool,
) -> Option<String> {
    let premix = slots[mode.premix_slot().index() as usize];
    let postmix = slots[mode.postmix_slot().index() as usize];
    let pre_ok = matches!(premix, vxapo_driver::SlotValue::Guid(g) if g == CLSID_VXAPO_PRE_MIX);
    let post_ok = matches!(postmix, vxapo_driver::SlotValue::Guid(g) if g == CLSID_VXAPO_POST_MIX);
    if pre_ok && (is_capture || post_ok) {
        None
    } else {
        let premix_label = slot_display(&premix);
        let postmix_label = slot_display(&postmix);
        Some(format!("PreMix={premix_label} PostMix={postmix_label}"))
    }
}

/// 检测设备上 EAPO 安装状态（哪些槽位被 EAPO PreMix/PostMix 占用）。
///
/// 直接比较 GUID 常量（`knowledge::EAPO_PRE_MIX_CLSID` / `EAPO_POST_MIX_CLSID`，
/// 与 KNOWN_APO_CLSIDS 的两个 EAPO key 同源），逐槽位比 GUID，省去字符串归一化。
/// 返回 None = 无 EAPO。
pub(super) fn detect_eapo_status(slots: &[vxapo_driver::SlotValue; 5]) -> Option<String> {
    const SLOT_NAMES: [&str; 5] = ["LFX", "GFX", "SFX", "MFX", "EFX"];

    let mut pre_slot: Option<&str> = None;
    let mut post_slot: Option<&str> = None;
    for (s, val) in slots.iter().enumerate() {
        if let vxapo_driver::SlotValue::Guid(g) = val {
            if *g == EAPO_PRE_MIX_CLSID {
                pre_slot = Some(SLOT_NAMES[s]);
            }
            if *g == EAPO_POST_MIX_CLSID {
                post_slot = Some(SLOT_NAMES[s]);
            }
        }
    }
    match (pre_slot, post_slot) {
        (Some(p), Some(q)) => Some(if lang() == Lang::En {
            format!("EAPO installed: PreMix=({p}) + PostMix=({q})")
        } else {
            format!("EAPO 已安装：PreMix=({p}) + PostMix=({q})")
        }),
        (Some(p), None) => Some(if lang() == Lang::En {
            format!("EAPO partially installed: PreMix only ({p})")
        } else {
            format!("EAPO 部分安装：仅 PreMix=({p})")
        }),
        (None, Some(q)) => Some(if lang() == Lang::En {
            format!("EAPO partially installed: PostMix only ({q})")
        } else {
            format!("EAPO 部分安装：仅 PostMix=({q})")
        }),
        (None, None) => None,
    }
}

/// 槽位 GUID → 友好名（EAPO/VxAPO CLSID 映射）。
///
/// 输入来自 `format!("{g:?}")`（windows-rs GUID Debug，大小写/花括号不确定），
/// 归一化后查预归一化表（`knowledge::KNOWN_APO_CLSIDS_NORMALIZED`，首次访问
/// 建表一次），每次调用只做一次归一化与一次查表。
pub(super) fn slot_friendly(clsid: &str) -> Option<String> {
    let normalized = normalize_clsid(clsid);
    KNOWN_APO_CLSIDS_NORMALIZED
        .get(&normalized)
        .map(|v| (*v).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::knowledge;
    use vxapo_driver::{InstallMode, SlotValue};
    use windows::core::GUID;

    fn slots_with(premix: SlotValue, postmix: SlotValue) -> [SlotValue; 5] {
        let mut slots = [SlotValue::NoValue; 5];
        // SfxEfx: premix = SFX(2), postmix = EFX(4)。
        slots[2] = premix;
        slots[4] = postmix;
        slots
    }

    #[test]
    fn capture_only_checks_premix_slot() {
        let slots = slots_with(SlotValue::Guid(CLSID_VXAPO_PRE_MIX), SlotValue::NoValue);
        assert_eq!(detect_lost_slot(&slots, InstallMode::SfxEfx, true), None);
        assert!(detect_lost_slot(&slots, InstallMode::SfxEfx, false).is_some());
    }

    #[test]
    fn lost_slot_message_names_takeover_apo() {
        let eapo_pre = knowledge::EAPO_PRE_MIX_CLSID;
        let eapo_post = knowledge::EAPO_POST_MIX_CLSID;
        let slots = slots_with(SlotValue::Guid(eapo_pre), SlotValue::Guid(eapo_post));
        let msg = detect_lost_slot(&slots, InstallMode::SfxEfx, false).unwrap();
        assert!(msg.contains("Equalizer APO PreMix"), "{msg}");
        assert!(msg.contains("Equalizer APO PostMix"), "{msg}");
    }

    #[test]
    fn lost_slot_empty_slots_are_labelled() {
        let slots = slots_with(SlotValue::NoValue, SlotValue::NoKey);
        let msg = detect_lost_slot(&slots, InstallMode::SfxEfx, false).unwrap();
        assert!(msg.contains("PreMix="), "{msg}");
        assert!(!msg.contains("PreMix= "), "{msg}");
    }

    #[test]
    fn slot_friendly_maps_known_clsids_case_insensitively() {
        let vxapo_pre = format!("{:?}", CLSID_VXAPO_PRE_MIX);
        assert_eq!(slot_friendly(&vxapo_pre).as_deref(), Some("VxAPO PreMix"));
        assert_eq!(
            slot_friendly(&format!("{{{}}}", vxapo_pre.to_lowercase())).as_deref(),
            Some("VxAPO PreMix")
        );
        let unknown = GUID::zeroed();
        assert_eq!(slot_friendly(&format!("{unknown:?}")), None);
    }

    #[test]
    fn detect_eapo_status_reports_both_and_partial() {
        let mut slots = [SlotValue::NoValue; 5];
        slots[2] = SlotValue::Guid(knowledge::EAPO_PRE_MIX_CLSID);
        assert!(detect_eapo_status(&slots).is_some());
        slots[4] = SlotValue::Guid(knowledge::EAPO_POST_MIX_CLSID);
        let both = detect_eapo_status(&slots).unwrap();
        assert!(both.contains("SFX") && both.contains("EFX"), "{both}");
        assert_eq!(detect_eapo_status(&[SlotValue::NoValue; 5]), None);
    }
}
