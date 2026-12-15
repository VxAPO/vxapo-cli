//! commands/snapshot.rs — 安装快照建立/对比/回滚

use super::*;

/// 快照文件路径：`{driver snapshot_dir}\{guid}.json`（目录与 driver 迁移备份共用）。
pub(super) fn snapshot_path(guid: &str) -> String {
    Path::new(snapshot_dir())
        .join(format!("{guid}.json"))
        .display()
        .to_string()
}

pub(super) fn snapshot_exists(guid: &str) -> bool {
    Path::new(&snapshot_path(guid)).exists()
}

/// 捕获设备注册表状态（FxProperties 5 槽位 + childApoPath + DisableEnhancements），不含 config。
/// 基线只保留首次捕获的内容：文件已存在时不覆盖，供 `snapshot diff` 对照安装前状态。
/// `quiet=true` 时不打印成功行（`--json` 与验证事件流用）。
pub fn snapshot_device(guid: &str, quiet: bool) -> Result<(), String> {
    let path = snapshot_path(guid);
    if Path::new(&path).exists() {
        return Ok(());
    }
    let snapshot = capture_snapshot(guid)?;
    if let Some(parent) = Path::new(&path).parent() {
        std::fs::create_dir_all(parent).map_err(|e| {
            if lang() == Lang::En {
                format!("Failed to create snapshot directory: {e}")
            } else {
                format!("创建快照目录失败：{e}")
            }
        })?;
    }
    std::fs::write(&path, &snapshot).map_err(|e| {
        if lang() == Lang::En {
            format!("Failed to write snapshot: {e}")
        } else {
            format!("写快照失败：{e}")
        }
    })?;
    if !quiet {
        if lang() == Lang::En {
            println!("✓ Snapshot saved: {path}");
        } else {
            println!("✓ 快照已保存：{path}");
        }
    }
    Ok(())
}

/// 捕获当前注册表状态（JSON 对象文本：`slots` / `child_premix` / `child_postmix` / `child_apo_key_exists`）。
pub(super) fn capture_snapshot(guid: &str) -> Result<String, String> {
    // FxProperties 5 槽位 + childApoPath 安装信息区 + DisableEnhancements。
    // 经 driver：enumerate_devices 拿槽位 + read_child_apo_guid / child_apo_key_exists 判定。
    let devices = enumerate_devices().map_err(|e| {
        if lang() == Lang::En {
            format!("Enumeration failed: {e}")
        } else {
            format!("枚举失败：{e}")
        }
    })?;
    let d = devices
        .iter()
        .find(|d| {
            d.endpoint
                .as_ref()
                .map(|e| e.endpoint_guid.eq_ignore_ascii_case(guid))
                .unwrap_or(false)
        })
        .ok_or_else(|| "设备不在枚举列表".to_string())?;
    let slots: Vec<serde_json::Value> = d
        .slots
        .iter()
        .enumerate()
        .map(|(i, val)| {
            let label = match val {
                vxapo_driver::SlotValue::Guid(g) => format!("{g:?}"),
                vxapo_driver::SlotValue::NoKey => "(NoKey)".to_string(),
                vxapo_driver::SlotValue::NoValue => "(NoValue)".to_string(),
            };
            serde_json::json!({"slot": format!("slot_{i}"), "value": label})
        })
        .collect();
    let premix = read_child_apo_guid(guid, ChildApoKind::PreMix)
        .map(|g| format!("{g:?}"))
        .unwrap_or_default();
    let postmix = read_child_apo_guid(guid, ChildApoKind::PostMix)
        .map(|g| format!("{g:?}"))
        .unwrap_or_default();
    Ok(serde_json::json!({
        "slots": slots,
        "child_premix": premix,
        "child_postmix": postmix,
        "child_apo_key_exists": vxapo_driver::child_apo_key_exists(guid),
    })
    .to_string())
}

/// 快照 diff 的纯计算结果（I/O 与打印留在 `snapshot_diff`，本结构与 `diff_snapshots` 可单测）。
struct SnapshotDiff {
    adds: usize,
    dels: usize,
    mods: usize,
    same: usize,
    /// 逐项去向，顺序：当前侧按行序（无变化 / 修改 / 新增）→ 基线侧被删除项。
    /// 每项为 `(键, 基线值, 当前值)`；某一侧为 `None` 表示该项只存在于另一侧。
    entries: Vec<(String, Option<String>, Option<String>)>,
}

/// 纯函数：对比两份快照 JSON 文本（`slots` 展开为 `slot_N`，顶层字段按原名）。
/// 非 JSON 或格式不符的输入返回空列表（视为空基线）。
fn diff_snapshots(baseline: &str, current: &str) -> SnapshotDiff {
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

/// 基线 vs 当前 diff（`~` 修改 / `+` 新增 / `-` 删除 / 其余无变化，返回统计行文本）。
pub fn snapshot_diff(guid: &str) -> Result<String, String> {
    let diff = compute_snapshot_diff(guid)?;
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
    Ok(diff.summary())
}

/// 快照 diff 的 JSON 形状：`{entries: [{key, baseline, current}], summary}`。
pub fn snapshot_diff_json(guid: &str) -> Result<(), String> {
    let diff = compute_snapshot_diff(guid)?;
    let entries: Vec<serde_json::Value> = diff
        .entries
        .iter()
        .map(|(k, old, new)| serde_json::json!({"key": k, "baseline": old, "current": new}))
        .collect();
    println!(
        "{}",
        serde_json::json!({"entries": entries, "summary": diff.summary()})
    );
    Ok(())
}

/// 读取基线并计算 diff（纯计算与 I/O 在此，打印在调用方）。
fn compute_snapshot_diff(guid: &str) -> Result<SnapshotDiff, String> {
    let path = snapshot_path(guid);
    let baseline = std::fs::read_to_string(&path).map_err(|_| {
        if lang() == Lang::En {
            "No baseline: run install first to create a snapshot".to_string()
        } else {
            "无基线：先 install 建立快照".to_string()
        }
    })?;
    let current = capture_snapshot(guid)?;
    Ok(diff_snapshots(&baseline, &current))
}

impl SnapshotDiff {
    /// 统计行文本（按语言）。
    fn summary(&self) -> String {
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

/// snapshot restore：卸载 VxAPO 并清空槽位/安装信息区。
/// 基线文件仅用于 `snapshot diff` 对照；本命令不读取基线内容，不重建基线中的槽位值。
pub fn snapshot_restore(guid: &str) -> Result<(), String> {
    require_admin()?;
    if !snapshot_exists(guid) {
        if lang() == Lang::En {
            return Err("No baseline to restore".to_string());
        } else {
            return Err("无基线可恢复".to_string());
        }
    }
    uninstall_endpoint(guid).map_err(|e| {
        if lang() == Lang::En {
            format!("Restore failed (uninstall): {e}")
        } else {
            format!("恢复失败（uninstall）：{e}")
        }
    })?;
    if lang() == Lang::En {
        println!(
            "✓ Slots cleared and childApoPath removed (the baseline file is kept for snapshot diff). Run install to return to installed state."
        );
    } else {
        println!(
            "✓ 已清空槽位并删除 childApoPath（基线文件保留供 snapshot diff 对照）。如需回到安装态，请 install。"
        );
    }
    Ok(())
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
