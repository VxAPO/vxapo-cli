//! commands/stale.rs — 旧 GUID 残留的列表 / 迁移 / 清理 / ACL 修复

use vxapo_driver::{cleanup_orphan, fix_config_acl, list_stale_installs, migrate_install};
use vxapo_protocol::{CliOk, MigrationReport, StaleInstall, StaleMatchedBy, StaleTargetState};

use crate::i18n::tr;
use crate::mode::canonical_mode;

use super::admin::require_admin;

/// 旧 GUID 残留列表：扫描软件信息区 / ProgramData，并匹配当前活跃端点。
pub fn stale_list(json: bool) -> Result<(), String> {
    let list = list_stale_installs().map_err(|e| e.to_string())?;
    if json {
        // 对外契约类型（protocol）：映射集中在 cli 侧，protocol 不依赖 driver。
        let contract: Vec<StaleInstall> = list.iter().map(contract_stale).collect();
        println!(
            "{}",
            serde_json::to_string(&contract).map_err(|e| e.to_string())?
        );
        return Ok(());
    }
    if list.is_empty() {
        println!("{}", tr("（无旧 GUID 残留）", "(no stale GUID records)"));
        return Ok(());
    }
    for item in list {
        println!("{}  {}", item.guid, stale_state_label(&item.target_state));
        println!(
            "     device: {}  matched_by: {}",
            if item.device_instance_id.is_empty() {
                "-"
            } else {
                item.device_instance_id.as_str()
            },
            item.matched_by.clone().unwrap_or_else(|| "-".to_string())
        );
        if let Some(target) = item.target_guid {
            println!(
                "     target: {}  {}",
                target,
                item.target_name.unwrap_or_default()
            );
        }
        println!(
            "     mode: {}  config: {}  snapshot: {}",
            canonical_mode(&item.inferred_mode),
            item.config_path.unwrap_or_else(|| "-".to_string()),
            item.snapshot_path.unwrap_or_else(|| "-".to_string())
        );
    }
    Ok(())
}

/// 迁移旧 GUID 安装到当前端点，并清理旧记录。
pub fn stale_migrate(
    from: &str,
    to: &str,
    config_from: Option<&str>,
    snapshot_from: Option<&str>,
    json: bool,
) -> Result<(), String> {
    require_admin()?;
    // 迁移不停服：写/删端点 FxProperties 值只需要句柄具备 KEY_SET_VALUE
    // （`RegKey::open_for_write` 即是），与 audiodg 是否持有点端无关，在活动音频流
    // 上删除槽位值同样成功。修复分支若真的改写了槽位，由 driver 在写完后重启端点
    // 让变更生效（引擎会缓存端点 APO 链，只改注册表不会立刻重载）。
    let mut report =
        migrate_install(from, to, config_from, snapshot_from).map_err(|e| e.to_string())?;
    // 兜底：确保音频服务处于运行状态（已运行则幂等返回，不重启）；
    // 失败时记入报告 warnings（JSON 与文本模式都可见）。
    if let Err(e) = vxapo_driver::ensure_audio_service_running() {
        report.warnings.push(format!("确保音频服务运行失败：{e}"));
    }
    if json {
        println!(
            "{}",
            serde_json::to_string(&contract_report(&report)).map_err(|e| e.to_string())?
        );
    } else {
        println!("{} {} -> {}", tr("✓ 已迁移", "✓ migrated"), from, to);
        for w in &report.warnings {
            eprintln!("⚠ {w}");
        }
    }
    Ok(())
}

/// 清理无法匹配活跃端点的旧 GUID 记录。
pub fn stale_cleanup(guid: &str, json: bool) -> Result<(), String> {
    require_admin()?;
    cleanup_orphan(guid).map_err(|e| e.to_string())?;
    if json {
        println!("{}", CliOk::new(guid, tr("已清理", "cleaned")).to_json());
    } else {
        println!("✓ {} {guid}", tr("已清理", "cleaned"));
    }
    Ok(())
}

/// 修复迁移后 config/snapshot 的用户 ACL。
pub fn stale_fix_acl(guid: &str, json: bool) -> Result<(), String> {
    require_admin()?;
    fix_config_acl(guid).map_err(|e| e.to_string())?;
    if json {
        println!(
            "{}",
            CliOk::new(guid, tr("ACL 已修复", "acl-fixed")).to_json()
        );
    } else {
        println!("✓ {guid} ACL fixed");
    }
    Ok(())
}

/// driver `target_state` 文本 → 当前语言文案。
fn stale_state_label(state: &str) -> String {
    match state {
        "matched_partial" => tr("部分匹配", "matched_partial").to_string(),
        "matched_healthy" => tr("匹配且健康", "matched_healthy").to_string(),
        "unmatched" => tr("未匹配", "unmatched").to_string(),
        other => other.to_string(),
    }
}

// ── driver 类型 → 对外契约类型（映射集中在此，protocol 不依赖 driver）──────────
//
// `matched_by` / `target_state` 在 driver 侧是 `String`，取值由 driver 定义。
// 到契约层收敛为枚举，未知取值按最保守分支处理（见下方注释）。

/// driver 残留记录 → `vxapo_protocol::StaleInstall`。
pub(super) fn contract_stale(s: &vxapo_driver::StaleInstall) -> StaleInstall {
    StaleInstall {
        guid: s.guid.clone(),
        device_instance_id: s.device_instance_id.clone(),
        display_name: s.display_name.clone(),
        matched_by: s.matched_by.as_deref().map(|m| match m {
            "endpoint_history" => StaleMatchedBy::EndpointHistory,
            "device_instance_id" => StaleMatchedBy::DeviceInstanceId,
            "stored_identity" => StaleMatchedBy::StoredIdentity,
            "hardware_id" => StaleMatchedBy::HardwareId,
            // 未知来源（driver 新增）→ 硬件 ID 兜底：语义上同属「间接命中」。
            _ => StaleMatchedBy::HardwareId,
        }),
        config_path: s.config_path.clone(),
        config_mtime_ms: s.config_mtime_ms,
        snapshot_path: s.snapshot_path.clone(),
        snapshot_mtime_ms: s.snapshot_mtime_ms,
        premix_slot: s.premix_slot.clone(),
        postmix_slot: s.postmix_slot.clone(),
        inferred_mode: s.inferred_mode.clone(),
        has_child_backup: s.has_child_backup,
        has_sysfx_backup: s.has_sysfx_backup,
        target_guid: s.target_guid.clone(),
        target_name: s.target_name.clone(),
        target_state: match s.target_state.as_str() {
            "matched_partial" => StaleTargetState::MatchedPartial,
            "matched_healthy" => StaleTargetState::MatchedHealthy,
            // 未知状态 → unmatched（最保守：只给清理出口，不提示迁移）。
            _ => StaleTargetState::Unmatched,
        },
        // 未知/未命中一律不可自动修复（最保守）。
        auto_repairable: s.auto_repairable
            && matches!(
                s.target_state.as_str(),
                "matched_partial" | "matched_healthy"
            ),
    }
}

/// driver 迁移报告 → `vxapo_protocol::MigrationReport`。
pub(super) fn contract_report(r: &vxapo_driver::MigrationReport) -> MigrationReport {
    MigrationReport {
        success: r.success,
        target_guid: r.target_guid.clone(),
        config_from: r.config_from.clone(),
        snapshot_from: r.snapshot_from.clone(),
        config_migrated: r.config_migrated,
        snapshot_migrated: r.snapshot_migrated,
        install_repaired: r.install_repaired,
        removed_guids: r.removed_guids.clone(),
        warnings: r.warnings.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn driver_stale() -> vxapo_driver::StaleInstall {
        vxapo_driver::StaleInstall {
            guid: "{A}".into(),
            device_instance_id: "SWD\\VID".into(),
            display_name: "Speakers".into(),
            matched_by: Some("endpoint_history".into()),
            config_path: None,
            config_mtime_ms: None,
            snapshot_path: None,
            snapshot_mtime_ms: None,
            premix_slot: None,
            postmix_slot: None,
            inferred_mode: "SfxEfx".into(),
            has_child_backup: false,
            has_sysfx_backup: false,
            target_guid: Some("{B}".into()),
            target_name: Some("Speakers".into()),
            target_state: "matched_partial".into(),
            auto_repairable: true,
        }
    }

    #[test]
    fn contract_stale_maps_known_values() {
        let c = contract_stale(&driver_stale());
        assert_eq!(c.matched_by, Some(StaleMatchedBy::EndpointHistory));
        assert_eq!(c.target_state, StaleTargetState::MatchedPartial);
        assert!(c.auto_repairable);
    }

    #[test]
    fn contract_stale_uses_conservative_fallback_for_unknown() {
        let mut s = driver_stale();
        s.matched_by = Some("future_source".into());
        s.target_state = "future_state".into();
        s.auto_repairable = true;
        let c = contract_stale(&s);
        assert_eq!(c.matched_by, Some(StaleMatchedBy::HardwareId));
        assert_eq!(c.target_state, StaleTargetState::Unmatched);
        assert!(!c.auto_repairable);
    }

    #[test]
    fn contract_report_copies_fields() {
        let r = vxapo_driver::MigrationReport {
            success: true,
            target_guid: "{B}".into(),
            config_from: Some("{A}".into()),
            snapshot_from: None,
            config_migrated: true,
            snapshot_migrated: false,
            install_repaired: true,
            removed_guids: vec!["{A}".into()],
            warnings: vec!["w".into()],
        };
        let c = contract_report(&r);
        assert!(c.success && c.config_migrated && c.install_repaired);
        assert_eq!(c.removed_guids, vec!["{A}".to_string()]);
        assert_eq!(c.warnings, vec!["w".to_string()]);
    }
}
