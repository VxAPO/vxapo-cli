//! CLI 命令层（install/uninstall/config/status/snapshot/stale）
//!
//! 分层：CLI 命令（参数解析）→ 本层辅助（resolve/snapshot）→ driver API（install 层唯一写入口）。
//! 约束：不触碰 pipeline/RT；不自行写注册表（经 driver Transaction）；config 写归 CLI。

use std::path::Path;

use vxapo_driver::{
    CLSID_VXAPO_POST_MIX, CLSID_VXAPO_PRE_MIX, ChildApoKind, InstallConfig, child_apo_key_exists,
    cleanup_orphan, device_config_path, enumerate_devices, find_endpoint_path, fix_config_acl,
    guid_to_string, install_endpoint, list_stale_installs, migrate_install, read_child_apo_guid,
    register_apo_with_path, snapshot_dir, uninstall_endpoint,
};

use vxapo_protocol::{
    CliOk, Device, DeviceKind, DeviceSlots, MigrationReport, StaleInstall, StaleMatchedBy,
    StaleTargetState,
};

use crate::i18n::{Lang, lang, tr};
use crate::verify::emit_phase;

// ── 子模块（设备解析 / 管理员检查 / 注册 / 状态 / 安装 / 卸载 / 配置 / 快照）────

mod admin;
mod config;
mod convert;
mod device;
mod effects;
mod install;
mod register;
mod snapshot;
mod status;
mod uninstall;

pub use admin::require_admin;
pub(crate) use config::config_show_impl;
pub use config::{config_convert, config_set, config_show};
pub use device::{DeviceRef, find_device_by_guid, resolve_device, resolve_device_in};
pub(crate) use device::{detect_install_mode, is_capture_endpoint};
pub use effects::effects_schema;
pub use install::{
    install, preview_install, stale_cleanup, stale_fix_acl, stale_list, stale_migrate,
};
pub use register::register;
pub use snapshot::{snapshot_device, snapshot_diff, snapshot_diff_json, snapshot_restore};
pub use status::{list_devices, show_device_status};
pub use uninstall::uninstall;
