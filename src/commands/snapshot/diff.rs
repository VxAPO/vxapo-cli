//! commands/snapshot/diff.rs — 快照 diff 纯计算与输出

use crate::i18n::{Lang, lang};

/// 快照 diff 的纯计算结果（I/O 与打印留在调用方，本结构与 `diff_snapshots` 可单测）。
pub(super) struct SnapshotDiff {
    pub(super) adds: usize,
    pub(super) dels: usize,
    pub(super) mods: usize,
    pub(super) same: usize,
    /// 逐项去向，顺序：当前侧按行序（无变化 / 修改 / 新增）→ 基线侧被删除项。
    /// 每项为 `(键, 基线值, 当前值)`；某一侧为 `None` 表示该项只存在于另一侧。
    pub(super) entries: Vec<(String, Option<String>, Option<String>)>,
}

/// 纯函数：对比两份快照 JSON 文本（`slots` 展开为 `slot_N`，顶层字段按原名）。
/// 非 JSON 或格式不符的输入返回空列表（视为空基线）。
pub(super) fn diff_snapshots(baseline: &str, current: &str) -> SnapshotDiff {
    let parse = |text: &str| -> Vec<(String, String)> {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(text) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        if let Some(slots) = v.get("slots").and_then(|s| s.as_array()) {
            for item in slots {
                if let (Some(slot), Some(value)) = (
                    item.get("slot").and_then(|s| s.as_str()),
                    item.get("value").and_then(|s| s.as_str()),
                ) {
                    out.push((slot.to_string(), value.to_string()));
                }
            }
        }
        for key in ["child_premix", "child_postmix", "child_apo_key_exists"] {
            if let Some(field) = v.get(key) {
                let value = match field {
                    serde_json::Value::String(s) => s.clone(),
                    other => other.to_string(),
                };
                out.push((key.to_string(), value));
            }
        }
        out
    };
    let b_lines = parse(baseline);
    let c_lines = parse(current);
    let mut diff = SnapshotDiff {
        adds: 0,
        dels: 0,
        mods: 0,
        same: 0,
        entries: Vec::new(),
    };
    for (k, v) in &c_lines {
        match b_lines.iter().find(|(bk, _)| bk == k) {
            Some((_, bv)) if bv == v => {
                diff.same += 1;
                diff.entries
                    .push((k.clone(), Some(bv.clone()), Some(v.clone())));
            }
            Some((_, bv)) => {
                diff.mods += 1;
                diff.entries
                    .push((k.clone(), Some(bv.clone()), Some(v.clone())));
            }
            None => {
                diff.adds += 1;
                diff.entries.push((k.clone(), None, Some(v.clone())));
            }
        }
    }
    for (k, bv) in &b_lines {
        if !c_lines.iter().any(|(ck, _)| ck == k) {
            diff.dels += 1;
            diff.entries.push((k.clone(), Some(bv.clone()), None));
        }
    }
    diff
}

impl SnapshotDiff {
    /// 统计行文本（按语言）。
    pub(super) fn summary(&self) -> String {
        let SnapshotDiff {
            adds,
            dels,
            mods,
            same,
            ..
        } = self;
        if lang() == Lang::En {
            format!(
                "Changes: +{adds} added / -{dels} deleted / ~{mods} modified / {same} unchanged"
            )
        } else {
            format!("变更：+{adds} 新增 / -{dels} 删除 / ~{mods} 修改 / {same} 无变化")
        }
    }
}

/// 把 diff 逐项打印到 stdout（`~` 修改 / `+` 新增 / `-` 删除 / 其余无变化）。
pub(super) fn print_diff(diff: &SnapshotDiff) {
    for (k, old, new) in &diff.entries {
        match (old, new) {
            (Some(bv), Some(v)) if bv == v => println!("    {} = {}", k, v),
            (Some(bv), Some(v)) => println!("~ {} = {bv} → {v}", k),
            (None, Some(v)) => println!("+ {} = {}", k, v),
            (Some(_), None) => {
                if lang() == Lang::En {
                    println!("- {} = (deleted)", k);
                } else {
                    println!("- {} = （已删除）", k);
                }
            }
            (None, None) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diff_counts_added_deleted_modified_unchanged() {
        let d = diff_snapshots(
            r#"{"slots":[{"slot":"slot_0","value":"A"},{"slot":"slot_1","value":"B"}],"child_premix":"X"}"#,
            r#"{"slots":[{"slot":"slot_0","value":"A"},{"slot":"slot_1","value":"C"},{"slot":"slot_2","value":"D"}]}"#,
        );
        assert_eq!((d.same, d.mods, d.adds, d.dels), (1, 1, 1, 1));
        // 顺序：当前侧行序（同/改/增），删除项置尾。
        let keys: Vec<&str> = d.entries.iter().map(|(k, _, _)| k.as_str()).collect();
        assert_eq!(keys, ["slot_0", "slot_1", "slot_2", "child_premix"]);
    }

    #[test]
    fn diff_ignores_lines_without_equals() {
        let d = diff_snapshots("not json", r#"{"slots":[{"slot":"slot_0","value":"A"}]}"#);
        assert_eq!((d.same, d.mods, d.adds, d.dels), (0, 0, 1, 0));
    }

    #[test]
    fn diff_ignores_unrelated_json_fields() {
        let d = diff_snapshots(
            r#"{"slots":[{"slot":"slot_0","value":"A"}],"other":1}"#,
            r#"{"slots":[{"slot":"slot_0","value":"A"}],"other":2}"#,
        );
        assert_eq!((d.same, d.mods, d.adds, d.dels), (1, 0, 0, 0));
    }

    #[test]
    fn diff_of_empty_baseline_lists_all_added() {
        let d = diff_snapshots(
            "",
            r#"{"slots":[{"slot":"slot_0","value":"A"},{"slot":"slot_1","value":"B"}]}"#,
        );
        assert_eq!((d.same, d.mods, d.adds, d.dels), (0, 0, 2, 0));
    }
}
