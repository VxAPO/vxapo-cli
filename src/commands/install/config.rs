//! commands/install/config.rs — 默认配置模板与落盘检查执行

use std::path::Path;

use vxapo_driver::device_config_path;

use crate::commands::DeviceRef;
use crate::i18n::{Lang, lang, tr};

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
