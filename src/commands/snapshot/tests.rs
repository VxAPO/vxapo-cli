//! commands/snapshot/tests.rs — 基线槽位解析、恢复报告与无基线路径的单测

use vxapo_driver::{RestoreReport, SlotValue, guid_to_string, parse_snapshot_guid};

use super::baseline::{
    format_restore_report, load_baseline_slots, no_baseline_error, parse_baseline_slots,
    parse_baseline_slots_for,
};
use crate::i18n::Lang;

const EAPO_CLSID: &str = "EACD2258-FCAC-4FF4-B36D-419E924A6D79";
const SECOND_CLSID: &str = "{d04e05a6-5d1f-4b8e-9e45-3f9b1a7c2d10}";

fn guid(text: &str) -> SlotValue {
    SlotValue::Guid(parse_snapshot_guid(text).expect("测试样本 GUID 必须合法"))
}

fn slots_json(slots: &[(&str, &str)]) -> String {
    let items: Vec<serde_json::Value> = slots
        .iter()
        .map(|(slot, value)| serde_json::json!({"slot": slot, "value": value}))
        .collect();
    serde_json::json!({"slots": items}).to_string()
}

#[test]
fn parse_baseline_slots_maps_guid_and_empty_sentinels() {
    let text = slots_json(&[
        ("slot_0", EAPO_CLSID),
        ("slot_1", SECOND_CLSID),
        ("slot_2", "(NoValue)"),
        ("slot_3", "(NoKey)"),
        ("slot_4", "{EACD2258-FCAC-4FF4-B36D-419E924A6D79}"),
    ]);
    let slots = parse_baseline_slots(&text).expect("合法基线应可解析");
    assert_eq!(
        slots,
        [
            guid(EAPO_CLSID),
            guid(SECOND_CLSID),
            SlotValue::NoValue,
            SlotValue::NoKey,
            guid(EAPO_CLSID),
        ]
    );
}

#[test]
fn parse_baseline_slots_ignores_other_top_level_fields() {
    let mut root: serde_json::Value = serde_json::from_str(&slots_json(&[
        ("slot_0", EAPO_CLSID),
        ("slot_1", "(NoValue)"),
        ("slot_2", "(NoKey)"),
        ("slot_3", "(NoKey)"),
        ("slot_4", "(NoValue)"),
    ]))
    .unwrap();
    root["child_premix"] = serde_json::json!("");
    root["child_apo_key_exists"] = serde_json::json!(false);
    let slots = parse_baseline_slots(&root.to_string()).expect("额外字段不影响槽位解析");
    assert_eq!(slots[0], guid(EAPO_CLSID));
    assert_eq!(slots[1], SlotValue::NoValue);
}

#[test]
fn parse_baseline_slots_rejects_bad_json() {
    let err = parse_baseline_slots("not json").unwrap_err();
    assert!(err.contains("JSON"), "{err}");
    let err = parse_baseline_slots("").unwrap_err();
    assert!(err.contains("JSON"), "{err}");
    let err = parse_baseline_slots("[]").unwrap_err();
    assert!(err.contains("slots"), "{err}");
}

#[test]
fn parse_baseline_slots_rejects_missing_or_non_array_slots() {
    let err = parse_baseline_slots(r#"{"child_premix":""}"#).unwrap_err();
    assert!(err.contains("缺少 slots"), "{err}");
    let err = parse_baseline_slots(r#"{"slots":{}}"#).unwrap_err();
    assert!(err.contains("不是数组"), "{err}");
    let err = parse_baseline_slots(r#"{"slots":"slot_0"}"#).unwrap_err();
    assert!(err.contains("不是数组"), "{err}");
}

#[test]
fn parse_baseline_slots_rejects_wrong_count() {
    let empty = slots_json(&[]);
    let err = parse_baseline_slots(&empty).unwrap_err();
    assert!(err.contains("正好 5 项") && err.contains("0 项"), "{err}");

    let four = slots_json(&[
        ("slot_0", "(NoKey)"),
        ("slot_1", "(NoKey)"),
        ("slot_2", "(NoKey)"),
        ("slot_3", "(NoKey)"),
    ]);
    let err = parse_baseline_slots(&four).unwrap_err();
    assert!(err.contains("正好 5 项") && err.contains("4 项"), "{err}");

    let six = slots_json(&[
        ("slot_0", "(NoKey)"),
        ("slot_1", "(NoKey)"),
        ("slot_2", "(NoKey)"),
        ("slot_3", "(NoKey)"),
        ("slot_4", "(NoKey)"),
        ("slot_5", "(NoKey)"),
    ]);
    let err = parse_baseline_slots(&six).unwrap_err();
    assert!(err.contains("正好 5 项") && err.contains("6 项"), "{err}");
}

#[test]
fn parse_baseline_slots_rejects_malformed_entries() {
    let missing_value = r#"{"slots":[{"slot":"slot_0"},{"slot":"slot_1","value":"(NoKey)"},{"slot":"slot_2","value":"(NoKey)"},{"slot":"slot_3","value":"(NoKey)"},{"slot":"slot_4","value":"(NoKey)"}]}"#;
    let err = parse_baseline_slots(missing_value).unwrap_err();
    assert!(err.contains("第 1 项"), "{err}");

    let numeric_value = r#"{"slots":[{"slot":"slot_0","value":7},{"slot":"slot_1","value":"(NoKey)"},{"slot":"slot_2","value":"(NoKey)"},{"slot":"slot_3","value":"(NoKey)"},{"slot":"slot_4","value":"(NoKey)"}]}"#;
    let err = parse_baseline_slots(numeric_value).unwrap_err();
    assert!(err.contains("第 1 项"), "{err}");

    let not_object = r#"{"slots":["slot_0","slot_1","slot_2","slot_3","slot_4"]}"#;
    let err = parse_baseline_slots(not_object).unwrap_err();
    assert!(err.contains("第 1 项"), "{err}");
}

#[test]
fn parse_baseline_slots_rejects_slot_name_mismatch_and_duplicates() {
    let swapped = slots_json(&[
        ("slot_1", "(NoKey)"),
        ("slot_0", "(NoKey)"),
        ("slot_2", "(NoKey)"),
        ("slot_3", "(NoKey)"),
        ("slot_4", "(NoKey)"),
    ]);
    let err = parse_baseline_slots(&swapped).unwrap_err();
    assert!(err.contains("slot_0") && err.contains("slot_1"), "{err}");

    let duplicate = slots_json(&[
        ("slot_0", "(NoKey)"),
        ("slot_0", "(NoKey)"),
        ("slot_2", "(NoKey)"),
        ("slot_3", "(NoKey)"),
        ("slot_4", "(NoKey)"),
    ]);
    let err = parse_baseline_slots(&duplicate).unwrap_err();
    assert!(err.contains("重复") && err.contains("slot_0"), "{err}");

    let unknown_name = slots_json(&[
        ("slot_0", "(NoKey)"),
        ("slot_1", "(NoKey)"),
        ("slot_2", "(NoKey)"),
        ("slot_3", "(NoKey)"),
        ("slot_9", "(NoKey)"),
    ]);
    let err = parse_baseline_slots(&unknown_name).unwrap_err();
    assert!(err.contains("slot_4") && err.contains("slot_9"), "{err}");
}

#[test]
fn parse_baseline_slots_rejects_invalid_guid_and_unknown_sentinel() {
    let bad_guid = slots_json(&[
        ("slot_0", "EACD2258-FCAC-4FF4-B36D-419E924A6D7"),
        ("slot_1", "(NoKey)"),
        ("slot_2", "(NoKey)"),
        ("slot_3", "(NoKey)"),
        ("slot_4", "(NoKey)"),
    ]);
    let err = parse_baseline_slots(&bad_guid).unwrap_err();
    assert!(err.contains("GUID") && err.contains("slot_0"), "{err}");

    let unknown = slots_json(&[
        ("slot_0", "(NoKey)"),
        ("slot_1", "(NoKey)"),
        ("slot_2", "(NoKey)"),
        ("slot_3", "({no-such-guid})"),
        ("slot_4", "(NoKey)"),
    ]);
    let err = parse_baseline_slots(&unknown).unwrap_err();
    assert!(err.contains("GUID") && err.contains("slot_3"), "{err}");
}

#[test]
fn parse_baseline_slots_error_reasons_follow_lang() {
    let text = r#"{"slots":[]}"#;
    let zh = parse_baseline_slots_for(text, Lang::Zh).unwrap_err();
    let en = parse_baseline_slots_for(text, Lang::En).unwrap_err();
    assert!(zh.contains("基线 slots 必须正好 5 项"), "{zh}");
    assert!(en.contains("exactly 5 entries"), "{en}");
    assert!(zh != en);

    let zh = parse_baseline_slots_for("{", Lang::Zh).unwrap_err();
    let en = parse_baseline_slots_for("{", Lang::En).unwrap_err();
    assert!(zh.contains("基线 JSON 解析失败"), "{zh}");
    assert!(en.contains("Failed to parse baseline JSON"), "{en}");
}

#[test]
fn format_restore_report_lists_restored_empty_and_skipped_slots() {
    let report = RestoreReport {
        restored_slots: vec!["{d04e05a6-5d1f-4b8e-9e45-3f9b1a7c2d10},0".to_string()],
        empty_slots: vec!["{d04e05a6-5d1f-4b8e-9e45-3f9b1a7c2d10},1".to_string()],
        skipped_slots: vec![(
            "{d04e05a6-5d1f-4b8e-9e45-3f9b1a7c2d10},2".to_string(),
            "基线记录为 VxAPO CLSID，请运行 install".to_string(),
        )],
        warnings: vec!["示例告警".to_string()],
    };
    let zh = format_restore_report(&report, Lang::Zh);
    assert!(zh.contains("已卸载 VxAPO"), "{zh}");
    assert!(zh.contains("仅恢复 5 个槽位占用"), "{zh}");
    assert!(zh.contains("基线文件保留供 snapshot diff 对照"), "{zh}");
    assert!(zh.contains("写回槽位（1）"), "{zh}");
    assert!(zh.contains(",0"), "{zh}");
    assert!(zh.contains("空槽位（1）"), "{zh}");
    assert!(zh.contains(",1"), "{zh}");
    assert!(zh.contains("跳过槽位（保留现状，1）"), "{zh}");
    assert!(
        zh.contains(",2：基线记录为 VxAPO CLSID，请运行 install"),
        "{zh}"
    );
    assert!(zh.contains("告警（1）") && zh.contains("示例告警"), "{zh}");

    let en = format_restore_report(&report, Lang::En);
    assert!(en.contains("VxAPO uninstalled"), "{en}");
    assert!(en.contains("5 slots only"), "{en}");
    assert!(en.contains("Restored slots (1)"), "{en}");
    assert!(en.contains("Empty slots (1)"), "{en}");
    assert!(en.contains("Skipped slots (1)"), "{en}");
    assert!(
        en.contains(",2: 基线记录为 VxAPO CLSID，请运行 install"),
        "{en}"
    );
    assert!(
        en.contains("Warnings (1)") && en.contains("示例告警"),
        "{en}"
    );
}

#[test]
fn format_restore_report_omits_optional_sections_when_empty() {
    let report = RestoreReport::default();
    let zh = format_restore_report(&report, Lang::Zh);
    assert!(zh.contains("写回槽位（0）"), "{zh}");
    assert!(zh.contains("空槽位（0）"), "{zh}");
    assert!(!zh.contains("跳过槽位"), "{zh}");
    assert!(!zh.contains("告警"), "{zh}");
    let en = format_restore_report(&report, Lang::En);
    assert!(en.contains("Restored slots (0)"), "{en}");
    assert!(en.contains("Empty slots (0)"), "{en}");
    assert!(!en.contains("Skipped slots"), "{en}");
    assert!(!en.contains("Warnings"), "{en}");
}

fn temp_baseline_dir(tag: &str) -> std::path::PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!("vxapo-cli-{tag}-{}-{nanos}", std::process::id()))
}

#[test]
fn load_baseline_slots_reports_missing_file_without_parsing() {
    let missing = temp_baseline_dir("no-baseline").join("absent.json");
    assert_eq!(load_baseline_slots(&missing).unwrap(), None);
}

#[test]
fn load_baseline_slots_reads_existing_file_and_reports_bad_json() {
    let dir = temp_baseline_dir("baseline-file");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("sample.json");
    let text = slots_json(&[
        ("slot_0", EAPO_CLSID),
        ("slot_1", "(NoValue)"),
        ("slot_2", "(NoKey)"),
        ("slot_3", "(NoKey)"),
        ("slot_4", "(NoValue)"),
    ]);
    std::fs::write(&path, &text).unwrap();
    let slots = load_baseline_slots(&path)
        .unwrap()
        .expect("基线存在应返回槽位");
    assert_eq!(slots[0], guid(EAPO_CLSID));
    assert_eq!(slots[1], SlotValue::NoValue);
    assert_eq!(slots[2], SlotValue::NoKey);

    std::fs::write(&path, "not json").unwrap();
    let err = load_baseline_slots(&path).unwrap_err();
    assert!(err.contains("JSON"), "{err}");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn no_baseline_error_follows_lang() {
    assert_eq!(no_baseline_error(Lang::Zh), "无基线可恢复");
    assert_eq!(no_baseline_error(Lang::En), "No baseline to restore");
}

#[test]
fn baseline_roundtrip_uses_driver_guid_format() {
    let text = slots_json(&[
        ("slot_0", EAPO_CLSID),
        ("slot_1", "(NoValue)"),
        ("slot_2", "(NoKey)"),
        ("slot_3", "(NoKey)"),
        ("slot_4", "(NoValue)"),
    ]);
    let slots = parse_baseline_slots(&text).unwrap();
    let Some(SlotValue::Guid(g)) = Some(slots[0]) else {
        panic!("slot_0 应为 GUID");
    };
    assert_eq!(guid_to_string(&g), "{EACD2258-FCAC-4FF4-B36D-419E924A6D79}");
}
