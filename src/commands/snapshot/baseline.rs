//! commands/snapshot/baseline.rs — 快照基线槽位解析与恢复报告渲染

use std::path::Path;

use vxapo_driver::{RestoreReport, SlotValue, parse_snapshot_guid};

use crate::i18n::{Lang, lang};

/// 基线槽位个数（FxProperties 5 个槽位）。
const SLOT_COUNT: usize = 5;

/// 把 `RestoreReport` 渲染为多行文本（写回、空、跳过槽位与告警）。
pub(super) fn format_restore_report(report: &RestoreReport, lang: Lang) -> String {
    let sep = if lang == Lang::En { ": " } else { "：" };
    let mut lines: Vec<String> = Vec::new();
    if lang == Lang::En {
        lines.push(
            "✓ Snapshot baseline restored: VxAPO uninstalled, baseline third-party GUIDs written back to empty slots."
                .to_string(),
        );
        push_slot_names(
            &mut lines,
            format!("  Restored slots ({}):", report.restored_slots.len()),
            &report.restored_slots,
        );
        push_slot_names(
            &mut lines,
            format!("  Empty slots ({}):", report.empty_slots.len()),
            &report.empty_slots,
        );
        if !report.skipped_slots.is_empty() {
            lines.push(format!("  Skipped slots ({}):", report.skipped_slots.len()));
            for (name, reason) in &report.skipped_slots {
                lines.push(format!("    - {name}{sep}{reason}"));
            }
        }
        if !report.warnings.is_empty() {
            lines.push(format!("  ⚠ Warnings ({}):", report.warnings.len()));
            for warning in &report.warnings {
                lines.push(format!("    - {warning}"));
            }
        }
        lines.push(
            "  5 slots only; the Child APOs info area keeps its post-uninstall state. Baseline kept for snapshot diff; VxAPO-owned baseline slots are skipped. Run install to return to the installed state."
                .to_string(),
        );
    } else {
        lines.push(
            "✓ 快照基线恢复完成：已卸载 VxAPO，并按基线把第三方 GUID 写回当前为空的槽位。"
                .to_string(),
        );
        push_slot_names(
            &mut lines,
            format!("  写回槽位（{}）：", report.restored_slots.len()),
            &report.restored_slots,
        );
        push_slot_names(
            &mut lines,
            format!("  空槽位（{}）：", report.empty_slots.len()),
            &report.empty_slots,
        );
        if !report.skipped_slots.is_empty() {
            lines.push(format!(
                "  跳过槽位（保留现状，{}）：",
                report.skipped_slots.len()
            ));
            for (name, reason) in &report.skipped_slots {
                lines.push(format!("    - {name}{sep}{reason}"));
            }
        }
        if !report.warnings.is_empty() {
            lines.push(format!("  ⚠ 告警（{}）：", report.warnings.len()));
            for warning in &report.warnings {
                lines.push(format!("    - {warning}"));
            }
        }
        lines.push(
            "  仅恢复 5 个槽位占用，Child APOs 信息区保持卸载后的状态。基线文件保留供 snapshot diff 对照；基线记录为 VxAPO 自身的槽位会跳过。如需回到安装态请运行 install。"
                .to_string(),
        );
    }
    lines.join("\n")
}

fn push_slot_names(lines: &mut Vec<String>, header: String, names: &[String]) {
    lines.push(header);
    for name in names {
        lines.push(format!("    - {name}"));
    }
}

/// 无基线时的错误文本（按语言）。
pub(super) fn no_baseline_error(lang: Lang) -> String {
    message(
        lang,
        "无基线可恢复".to_string(),
        "No baseline to restore".to_string(),
    )
}

/// 读取并解析基线文件；文件不存在时返回 `None`。
pub(super) fn load_baseline_slots(path: &Path) -> Result<Option<[SlotValue; 5]>, String> {
    if !path.exists() {
        return Ok(None);
    }
    let text = std::fs::read_to_string(path).map_err(|e| {
        message(
            lang(),
            format!("读取基线文件失败（{}）：{e}", path.display()),
            format!("Failed to read baseline file {}: {e}", path.display()),
        )
    })?;
    parse_baseline_slots(&text).map(Some)
}

/// 解析基线 JSON 的 `slots` 数组为 5 个槽位值。
///
/// `(NoKey)` 与 `(NoValue)` 保持哨兵语义，其余文本经 `parse_snapshot_guid`
/// 接受无花括号与带花括号两种 GUID 形态。错误原因按当前语言返回。
pub(super) fn parse_baseline_slots(text: &str) -> Result<[SlotValue; 5], String> {
    parse_baseline_slots_for(text, lang())
}

/// 按指定语言解析基线槽位（供单测覆盖中英文错误原因）。
pub(super) fn parse_baseline_slots_for(text: &str, lang: Lang) -> Result<[SlotValue; 5], String> {
    let root: serde_json::Value = serde_json::from_str(text).map_err(|e| {
        message(
            lang,
            format!("基线 JSON 解析失败：{e}"),
            format!("Failed to parse baseline JSON: {e}"),
        )
    })?;
    let slots = match root.get("slots") {
        Some(serde_json::Value::Array(items)) => items,
        Some(_) => {
            return Err(message(
                lang,
                "基线 slots 字段不是数组".to_string(),
                "Baseline slots field is not an array".to_string(),
            ));
        }
        None => {
            return Err(message(
                lang,
                "基线缺少 slots 数组".to_string(),
                "Baseline is missing the slots array".to_string(),
            ));
        }
    };
    if slots.len() != SLOT_COUNT {
        return Err(message(
            lang,
            format!(
                "基线 slots 必须正好 {SLOT_COUNT} 项（实际 {} 项）",
                slots.len()
            ),
            format!(
                "Baseline slots must contain exactly {SLOT_COUNT} entries (found {})",
                slots.len()
            ),
        ));
    }
    let mut parsed: Vec<(&str, &str)> = Vec::with_capacity(SLOT_COUNT);
    for (index, item) in slots.iter().enumerate() {
        let slot = item.get("slot").and_then(|v| v.as_str());
        let value = item.get("value").and_then(|v| v.as_str());
        let (Some(slot), Some(value)) = (slot, value) else {
            return Err(message(
                lang,
                format!("基线 slots 第 {} 项缺少 slot/value 文本", index + 1),
                format!(
                    "Baseline slot entry {} is missing slot/value text",
                    index + 1
                ),
            ));
        };
        parsed.push((slot, value));
    }
    for (index, (name, _)) in parsed.iter().enumerate() {
        if parsed[..index].iter().any(|(prev, _)| prev == name) {
            return Err(message(
                lang,
                format!("基线 slots 槽位名重复：{name}"),
                format!("Duplicate slot name in baseline slots: {name}"),
            ));
        }
    }
    let mut out = [SlotValue::NoKey; SLOT_COUNT];
    for (index, (name, value)) in parsed.iter().enumerate() {
        let expected = format!("slot_{index}");
        if *name != expected {
            return Err(message(
                lang,
                format!(
                    "基线 slots 第 {} 项槽位名应为 {expected}，实际为 {name}",
                    index + 1
                ),
                format!(
                    "Baseline slot entry {} must be named {expected}, found {name}",
                    index + 1
                ),
            ));
        }
        out[index] = match *value {
            "(NoKey)" => SlotValue::NoKey,
            "(NoValue)" => SlotValue::NoValue,
            other => match parse_snapshot_guid(other) {
                Some(guid) => SlotValue::Guid(guid),
                None => {
                    return Err(message(
                        lang,
                        format!("基线槽位 {expected} 的 GUID 非法：{other}"),
                        format!("Invalid GUID in baseline slot {expected}: {other}"),
                    ));
                }
            },
        };
    }
    Ok(out)
}

fn message(lang: Lang, zh: String, en: String) -> String {
    if lang == Lang::En { en } else { zh }
}
