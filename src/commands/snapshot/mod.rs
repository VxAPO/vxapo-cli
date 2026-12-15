//! commands/snapshot/mod.rs — 安装快照建立/对比/恢复

mod diff;

use std::path::Path;

use vxapo_driver::{
    ChildApoKind, child_apo_key_exists, enumerate_devices, read_child_apo_guid, snapshot_dir,
    uninstall_endpoint,
};

use crate::i18n::{Lang, lang};
use crate::verify::emit_phase;

use super::admin::require_admin;
use diff::{SnapshotDiff, diff_snapshots, print_diff};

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
        "child_apo_key_exists": child_apo_key_exists(guid),
    })
    .to_string())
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

/// 基线 vs 当前 diff（`~` 修改 / `+` 新增 / `-` 删除 / 其余无变化，返回统计行文本）。
pub fn snapshot_diff(guid: &str) -> Result<String, String> {
    let diff = compute_snapshot_diff(guid)?;
    print_diff(&diff);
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
