//! commands/status/slots.rs — 槽位友好名、失守检测与 EAPO 状态

use vxapo_driver::{CLSID_VXAPO_POST_MIX, CLSID_VXAPO_PRE_MIX, InstallMode, SlotValue};

use crate::i18n::{Lang, lang, tr};
use crate::knowledge::{
    EAPO_POST_MIX_CLSID, EAPO_PRE_MIX_CLSID, KNOWN_APO_CLSIDS_NORMALIZED, normalize_clsid,
};

/// 端点流向是否采集（缺端点信息按播放处理）。
pub(super) fn is_capture_flow(flow: Option<vxapo_driver::Flow>) -> bool {
    matches!(flow, Some(vxapo_driver::Flow::Capture))
}

/// 槽位值展示：Guid 查友好名，空槽显示「空」。
fn slot_display(value: &SlotValue) -> String {
    match value {
        SlotValue::Guid(g) => {
            let gs = format!("{g:?}");
            slot_friendly(&gs).unwrap_or(gs)
        }
        SlotValue::NoValue | SlotValue::NoKey => tr("空", "empty").to_string(),
    }
}

/// 检测安装模式槽位是否失守；采集设备只装 PreMix，PostMix 不参与判定。
pub(super) fn detect_lost_slot(
    slots: &[SlotValue; 5],
    mode: InstallMode,
    is_capture: bool,
) -> Option<String> {
    let premix = slots[mode.premix_slot().index() as usize];
    let postmix = slots[mode.postmix_slot().index() as usize];
    let pre_ok = matches!(premix, SlotValue::Guid(g) if g == CLSID_VXAPO_PRE_MIX);
    let post_ok = matches!(postmix, SlotValue::Guid(g) if g == CLSID_VXAPO_POST_MIX);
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
pub(super) fn detect_eapo_status(slots: &[SlotValue; 5]) -> Option<String> {
    const SLOT_NAMES: [&str; 5] = ["LFX", "GFX", "SFX", "MFX", "EFX"];

    let mut pre_slot: Option<&str> = None;
    let mut post_slot: Option<&str> = None;
    for (s, val) in slots.iter().enumerate() {
        if let SlotValue::Guid(g) = val {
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
pub(crate) fn slot_friendly(clsid: &str) -> Option<String> {
    let normalized = normalize_clsid(clsid);
    KNOWN_APO_CLSIDS_NORMALIZED
        .get(&normalized)
        .map(|v| (*v).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::knowledge;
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
        let slots = slots_with(
            SlotValue::Guid(knowledge::EAPO_PRE_MIX_CLSID),
            SlotValue::Guid(knowledge::EAPO_POST_MIX_CLSID),
        );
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
