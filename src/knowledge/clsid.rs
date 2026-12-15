//! knowledge/clsid.rs — APO CLSID 常量、友好名表与归一化

use std::collections::HashMap;
use std::sync::LazyLock;

use vxapo_driver::{CLSID_VXAPO_POST_MIX, CLSID_VXAPO_PRE_MIX, guid_to_string};

/// APO CLSID → 友好名映射（EAPO/VxAPO pre/postmix 由实读源码确认）。
///
/// key 为 `{xxxxxxxx-...}` 小写带花括号（与 `slot_friendly` 的规范化输入一致）。
/// VxAPO 两个 key 由 driver 常量生成，避免字面量再次漂移；EAPO 的 CLSID 不属 VxAPO，
/// 仍以实读值记录。
pub static KNOWN_APO_CLSIDS: LazyLock<HashMap<String, &'static str>> = LazyLock::new(|| {
    let mut m = HashMap::new();
    m.insert(
        "{eacd2258-fcac-4ff4-b36d-419e924a6d79}".to_string(),
        "Equalizer APO PreMix",
    );
    m.insert(
        "{ec1cc9ce-faed-4822-828a-82a81a6f018f}".to_string(),
        "Equalizer APO PostMix",
    );
    m.insert(
        guid_to_string(&CLSID_VXAPO_PRE_MIX).to_lowercase(),
        "VxAPO PreMix",
    );
    m.insert(
        guid_to_string(&CLSID_VXAPO_POST_MIX).to_lowercase(),
        "VxAPO PostMix",
    );
    m
});

/// 规范化（去花括号 + 小写）CLSID → 友好名。
///
/// `slot_friendly` 每次调用都会收到 `format!("{g:?}")` 产物，逐条对
/// [`KNOWN_APO_CLSIDS`] 的 key 现做 `to_lowercase().replace()` 等于每次调用
/// 把静态表全量重新归一化一遍（每设备 5 槽 × 每槽 N 个 key 的字符串分配）。
/// 这张表只在首次访问时归一化一次。
pub static KNOWN_APO_CLSIDS_NORMALIZED: LazyLock<HashMap<String, &'static str>> =
    LazyLock::new(|| {
        KNOWN_APO_CLSIDS
            .iter()
            .map(|(k, v)| (normalize_clsid(k), *v))
            .collect()
    });

/// CLSID 字形归一化：去花括号 + 小写（`slot_friendly` 输入与表 key 的公共口径）。
pub fn normalize_clsid(clsid: &str) -> String {
    clsid.to_lowercase().replace(['{', '}'], "")
}

/// EAPO 槽位判定用 GUID 常量（与 [`KNOWN_APO_CLSIDS`] 的两个 EAPO key 同源）。
///
/// `detect_eapo_status` 直接比较 GUID，省去对每个槽位做
/// `format! + to_lowercase + replace` 字符串归一化。
/// 构造方式与 driver `sys/consts.rs` 的 CLSID 常量一致（const fn，无宏依赖）。
pub const EAPO_PRE_MIX_CLSID: windows::core::GUID = windows::core::GUID::from_values(
    0xEACD2258,
    0xFCAC,
    0x4FF4,
    [0xB3, 0x6D, 0x41, 0x9E, 0x92, 0x4A, 0x6D, 0x79],
);
pub const EAPO_POST_MIX_CLSID: windows::core::GUID = windows::core::GUID::from_values(
    0xEC1CC9CE,
    0xFAED,
    0x4822,
    [0x82, 0x8A, 0x82, 0xA8, 0x1A, 0x6F, 0x01, 0x8F],
);

pub const SYSTEM_APO_CLSIDS: &[&str] = &[
    "{da2c9ece-7418-4906-b4fa-0a00b3eb88aa}",
    "{c9453e73-8c5c-4463-9984-af8bab2f5447}",
    "{7ab03736-d528-4e73-905a-7e5e7f3b0b5c}",
    "{a29eb043-6ce2-4ee2-b38c-f58719e0d88f}",
    "{ab3b404a-b18f-4b4f-b91f-77f2de95eb18}",
    "{5860e1c5-f95c-4a7a-8ec8-8aef24f379a1}",
    "{a296d363-ee83-4af9-9be7-729c1296150a}",
    "{a69c91dc-11c4-414f-a919-4da8ea3f3ca6}",
    "{13ab3ebd-137e-4903-9d89-60be8277fd17}",
    "{6861cfdc-0461-49d5-a8df-be5acd02692f}",
    "{5860e1c5-f95c-4a7a-8ec8-8aef24f379a1}",
    "{00000000-0000-0000-0000-000000000000}",
];

/// CLSID 是否属于 Windows 系统默认 APO（用于区分系统默认与第三方增强）。
pub fn is_system_apo(clsid: &str) -> bool {
    let lower = clsid.to_lowercase();
    SYSTEM_APO_CLSIDS.iter().any(|s| *s == lower)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_clsid_strips_braces_and_lowercases() {
        assert_eq!(
            normalize_clsid("{EACD2258-FCAC-4FF4-B36D-419E924A6D79}"),
            "eacd2258-fcac-4ff4-b36d-419e924a6d79"
        );
        assert_eq!(
            normalize_clsid("eacd2258-fcac-4ff4-b36d-419e924a6d79"),
            "eacd2258-fcac-4ff4-b36d-419e924a6d79"
        );
    }

    #[test]
    fn known_apo_table_has_vxapo_and_eapo_entries() {
        let table = &*KNOWN_APO_CLSIDS_NORMALIZED;
        assert_eq!(
            table
                .get(&normalize_clsid("{eacd2258-fcac-4ff4-b36d-419e924a6d79}"))
                .copied(),
            Some("Equalizer APO PreMix")
        );
        assert_eq!(
            table
                .get(&normalize_clsid(&guid_to_string(&CLSID_VXAPO_PRE_MIX)))
                .copied(),
            Some("VxAPO PreMix")
        );
        assert_eq!(
            table
                .get(&normalize_clsid(&guid_to_string(&CLSID_VXAPO_POST_MIX)))
                .copied(),
            Some("VxAPO PostMix")
        );
    }

    #[test]
    fn system_apo_check_is_case_insensitive() {
        assert!(is_system_apo("{DA2C9ECE-7418-4906-B4FA-0A00B3EB88AA}"));
        assert!(!is_system_apo("{eacd2258-fcac-4ff4-b36d-419e924a6d79}"));
    }
}
