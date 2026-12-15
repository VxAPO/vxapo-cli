//! commands/install.rs — 安装编排（含旧 GUID 残留处理）

use std::path::Path;

use vxapo_driver::{InstallConfig, device_config_path, enumerate_devices, install_endpoint};
use vxapo_protocol::CliOk;

use crate::i18n::{Lang, lang, tr};
use crate::verify::emit_phase;

use super::admin::require_admin;
use super::device::{DeviceRef, find_device_by_guid, resolve_device, resolve_device_in};
use super::register::auto_register_driver;
use super::snapshot::snapshot_device;
use super::status::slot_friendly;

/// 安装前预览：设备 + 5 槽位占用摘要（交互菜单安装前展示）。
///
/// 展示当前谁占着 PreMix/PostMix 槽位（EAPO 等用友好名），
/// 供用户决定是否保留为子 APO。
pub fn preview_install(device_ref: &str) -> Result<String, String> {
    // 单次全量枚举：resolve 与配对查找共用同一份列表（同 show_device_status）。
    let devices = enumerate_devices().map_err(|e| {
        if lang() == Lang::En {
            format!("Failed to enumerate devices: {e}")
        } else {
            format!("枚举设备失败：{e}")
        }
    })?;
    let dev = resolve_device_in(device_ref, &devices)?;
    let d = find_device_by_guid(&devices, &dev.guid)?;
    let slot_names = ["LFX", "GFX", "SFX", "MFX", "EFX"];
    let mut lines = vec![if lang() == Lang::En {
        format!("  Device: {}", dev.name)
    } else {
        format!("  设备：{}", dev.name)
    }];
    for (i, val) in d.slots.iter().enumerate() {
        let label = match val {
            vxapo_driver::SlotValue::Guid(g) => {
                let gs = format!("{g:?}");
                slot_friendly(&gs).unwrap_or_else(|| gs.clone())
            }
            _ => "-".to_string(),
        };
        lines.push(format!("  {}[{}]: {label}", slot_names[i], i));
    }
    Ok(lines.join("\n"))
}

/// install 命令。
pub fn install(
    device_ref: &str,
    mode: Option<&str>,
    no_child: bool,
    json: bool,
    verify: bool,
    timeout_secs: u64,
    progress_file: Option<&Path>,
) -> Result<(), String> {
    require_admin()?;
    emit_phase(progress_file, "admin");
    emit_phase(progress_file, "resolve");
    let dev = resolve_device(device_ref)?;
    let mut config = InstallConfig::default_config();
    match mode {
        // 显式 --mode：用户覆盖，不探测。
        Some(m) => {
            config.install_mode = match m.to_lowercase().as_str() {
                "lfxgfx" => vxapo_driver::InstallMode::LfxGfx,
                "sfxmfx" => vxapo_driver::InstallMode::SfxMfx,
                "sfxefx" => vxapo_driver::InstallMode::SfxEfx,
                _ => {
                    if lang() == Lang::En {
                        return Err(format!("Invalid mode: {m} (LfxGfx/SfxMfx/SfxEfx)"));
                    } else {
                        return Err(format!("无效模式：{m}（LfxGfx/SfxMfx/SfxEfx）"));
                    }
                }
            };
        }
        // 缺省：自动探测（EAPO 三档，driver detect_mode_for_guid）。
        None => {
            config.install_mode = vxapo_driver::detect_mode_for_guid(&dev.guid);
            if !json {
                let name = crate::mode::mode_str(config.install_mode);
                if lang() == Lang::En {
                    println!("▶ Auto-detected install mode: {name}");
                } else {
                    println!("▶ 自动探测安装模式：{name}");
                }
            }
        }
    }
    config.use_original_apo_premix = !no_child;
    config.use_original_apo_postmix = !no_child;

    // 快照基线（安装前建立/替换；只注册表，config 不属 CLI 快照）。
    emit_phase(progress_file, "snapshot");
    let quiet = json || verify;
    if let Err(e) = snapshot_device(&dev.guid, quiet)
        && !quiet
    {
        if lang() == Lang::En {
            println!("⚠ Snapshot creation failed (continuing): {e}");
        } else {
            println!("⚠ 快照建立失败（继续安装）：{e}");
        }
    }

    // 每次安装都刷新全局 APO 注册（幂等）。
    // 旧机器可能已有 CLSID→DLL 绑定，但 AudioEngine\AudioProcessingObjects 键
    // 是缺字段/缺 MaxInstances 的旧注册，只按「绑定存在」跳过会继续拒载。
    emit_phase(progress_file, "register");
    auto_register_driver(quiet)?;

    if verify {
        // 先确保 config.toml 存在（缺省自动导入），再进入验证流程，
        // 使验证通过时的状态即最终可用状态。
        emit_phase(progress_file, "config");
        ensure_default_config(&dev, quiet);
        emit_phase(progress_file, "verify");
        crate::verify::install_verify(&dev, &config, timeout_secs, progress_file, json)
    } else {
        // DisableProtectedAudioDG、槽位/ProcessingModes 写入和安装后重启
        // 均由 driver install_endpoint 全流程处理，CLI 保持精简。
        install_endpoint(&dev.guid, &dev.name, &dev.connection, &config, true)
            .map_err(|e| {
                if lang() == Lang::En {
                    format!("install_endpoint failed: {e} (use vxapo-cli snapshot diff -d {} to view changes)", dev.guid)
                } else {
                    format!("install_endpoint 失败：{e}（可用 vxapo-cli snapshot diff -d {} 查看变更）", dev.guid)
                }
            })?;
        if json {
            println!(
                "{}",
                CliOk::new(&dev.guid, tr("已安装", "Installed"))
                    .with_mode(crate::mode::mode_str(config.install_mode))
                    .to_json()
            );
        } else {
            let mode_name = crate::mode::mode_str(config.install_mode);
            if lang() == Lang::En {
                println!(
                    "✓ Installed {} (mode {mode_name}, child APO keep={})",
                    dev.guid, !no_child
                );
            } else {
                println!(
                    "✓ 已安装 {}（模式 {mode_name}，子 APO 保留={}）",
                    dev.guid, !no_child
                );
            }
        }

        // 重启音频服务（依赖服务感知 + 轮询 RUNNING，best-effort），
        // 确保 audiodg 重新加载新注册的 APO。
        if !json {
            if lang() == Lang::En {
                println!("  Restarting audio service to apply changes...");
            } else {
                println!("  正在重启音频服务以应用变更…");
            }
        }
        let _ = vxapo_driver::restart_audio_service_wait(10, 15);

        ensure_default_config(&dev, quiet);
        Ok(())
    }
}

/// 内置默认配置：与 App 写盘形状一致（version=1 / enabled / [meta]），无效果器即 passthrough。
pub(super) const DEFAULT_CONFIG_TEMPLATE: &str =
    "version = 1\nenabled = true\n\n[meta]\napp = \"vxapo\"\nschema = 1\n";

/// 默认配置内容来源：exe 同级 `config.toml` 存在则读该文件，否则用内置模板。
/// 返回 `(内容, 来源描述)`。
pub(super) fn default_config_content(exe_dir: &Path) -> (String, String) {
    let default_src = exe_dir.join("config.toml");
    if default_src.exists() {
        match std::fs::read_to_string(&default_src) {
            Ok(src) => return (src, default_src.display().to_string()),
            Err(e) => {
                eprintln!(
                    "⚠ 读取 {} 失败：{e}（改用内置默认模板）",
                    default_src.display()
                );
            }
        }
    }
    (
        DEFAULT_CONFIG_TEMPLATE.to_string(),
        tr("内置默认模板", "built-in default template").to_string(),
    )
}

/// per-device config.toml 检查：缺失时写入默认配置（exe 同级模板或内置模板），
/// 使安装后的状态即可用状态；已有配置保持原样。
pub(super) fn ensure_default_config(dev: &DeviceRef, json: bool) {
    let path = device_config_path(&dev.guid);
    if Path::new(&path).exists() {
        return;
    }
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .unwrap_or_default();
    let (content, source) = default_config_content(&exe_dir);
    if let Some(parent) = Path::new(&path).parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    match std::fs::write(&path, &content) {
        Ok(()) => {
            if !json {
                if lang() == Lang::En {
                    println!("📄 Default config written ({source}) -> {path}");
                } else {
                    println!("📄 已写入默认配置（{source}）→ {path}");
                }
            }
        }
        Err(e) => {
            if !json {
                if lang() == Lang::En {
                    println!("⚠ Failed to write default config: {e}");
                } else {
                    println!("⚠ 写入默认配置失败：{e}");
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_template_is_valid_passthrough_model() {
        assert!(DEFAULT_CONFIG_TEMPLATE.contains("version = 1"));
        assert!(DEFAULT_CONFIG_TEMPLATE.contains("[meta]"));
        assert!(!DEFAULT_CONFIG_TEMPLATE.contains("[[effects]]"));
    }

    #[test]
    fn default_config_falls_back_to_builtin_when_no_exe_template() {
        let dir =
            std::env::temp_dir().join(format!("vxapo-cli-default-cfg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (content, source) = default_config_content(&dir);
        assert_eq!(content, DEFAULT_CONFIG_TEMPLATE);
        assert!(!source.contains("config.toml"), "{source}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn default_config_prefers_exe_side_template() {
        let dir =
            std::env::temp_dir().join(format!("vxapo-cli-default-cfg-file-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("config.toml"), "version = 1\n").unwrap();
        let (content, source) = default_config_content(&dir);
        assert_eq!(content, "version = 1\n");
        assert!(source.ends_with("config.toml"), "{source}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
