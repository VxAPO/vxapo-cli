//! commands/config.rs — config set/show/convert 命令层

use std::path::Path;

use vxapo_driver::device_config_path;
use vxapo_protocol::CliOk;

use super::convert::txt::convert_txt_to_toml;
use super::device::resolve_device;
use crate::i18n::{Lang, lang, tr};

/// config set：源文件内容原样写入 per-device config.toml。
pub fn config_set(device_ref: &str, file: &str, json: bool) -> Result<(), String> {
    let dev = resolve_device(device_ref)?;
    let src = std::fs::read_to_string(file).map_err(|e| {
        if lang() == Lang::En {
            format!("Failed to read source file {file}: {e}")
        } else {
            format!("读取源文件失败：{file}：{e}")
        }
    })?;
    let path = device_config_path(&dev.guid);
    if let Some(parent) = Path::new(&path).parent() {
        std::fs::create_dir_all(parent).map_err(|e| {
            if lang() == Lang::En {
                format!("Failed to create config directory: {e}")
            } else {
                format!("创建配置目录失败：{e}")
            }
        })?;
    }
    std::fs::write(&path, &src).map_err(|e| {
        if lang() == Lang::En {
            format!("Failed to write config: {e}")
        } else {
            format!("写入 config 失败：{e}")
        }
    })?;
    if !json {
        if lang() == Lang::En {
            println!("✓ Config written ({} bytes), reading back...", src.len());
        } else {
            println!("✓ config 已写入（{} 字节），读回校验中…", src.len());
        }
    }
    config_show_impl(&dev.guid, false, Some(true))?;
    if json {
        println!(
            "{}",
            CliOk::new(&dev.guid, tr("config 已写入", "config written")).to_json()
        );
    }
    Ok(())
}

/// config show：读回文件并打印（文件级读回验证，不解析 TOML）。
pub fn config_show(device_ref: &str) -> Result<(), String> {
    config_show_impl(device_ref, false, None)
}

/// config show 实现：`json=true` 时输出 `{path, content}`；`quiet=true` 时只做读回校验。
pub fn config_show_impl(device_ref: &str, json: bool, quiet: Option<bool>) -> Result<(), String> {
    let dev = resolve_device(device_ref)?;
    let path = device_config_path(&dev.guid);
    let content = match std::fs::read_to_string(&path) {
        Ok(c) => c,
        Err(_) => {
            if lang() == Lang::En {
                return Err("Not configured: config.toml does not exist (use config set -f <file> to write it)".to_string());
            } else {
                return Err(
                    "未配置：config.toml 不存在（可用 config set -f <file> 写入）".to_string(),
                );
            }
        }
    };
    if json {
        println!("{}", serde_json::json!({"path": path, "content": content}));
        return Ok(());
    }
    if quiet.unwrap_or(false) {
        return Ok(());
    }
    println!("--- config.toml ({path}) ---");
    println!("{content}");
    // 读回一致性验证（config show 读回验证，文件级；不解析 DSP 语义）。
    if lang() == Lang::En {
        println!("✓ File read back successfully ({} bytes)", content.len());
    } else {
        println!("✓ 文件可读回（{} 字节）", content.len());
    }
    Ok(())
}

/// config convert：旧 EAPO 风格 txt → config.toml（迁移期工具）。
pub fn config_convert(src: &str, out: Option<&str>, json: bool) -> Result<(), String> {
    let text = std::fs::read_to_string(src).map_err(|e| {
        if lang() == Lang::En {
            format!("Failed to read {src}: {e}")
        } else {
            format!("读取失败：{src}：{e}")
        }
    })?;
    let toml = convert_txt_to_toml(&text)?;
    let out_path = out
        .map(|s| s.to_string())
        .unwrap_or_else(|| Path::new(src).with_extension("toml").display().to_string());
    std::fs::write(&out_path, &toml).map_err(|e| {
        if lang() == Lang::En {
            format!("Failed to write {out_path}: {e}")
        } else {
            format!("写入失败：{out_path}：{e}")
        }
    })?;
    if json {
        println!(
            "{}",
            serde_json::json!({"source": src, "output": out_path, "toml": toml})
        );
    } else {
        if lang() == Lang::En {
            println!("✓ Converted {} -> {}", src, out_path);
        } else {
            println!("✓ 已转换 {} → {}", src, out_path);
        }
        println!("--- 输出预览 ---");
        println!("{toml}");
    }
    Ok(())
}
