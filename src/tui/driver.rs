//! tui/driver.rs — Driver 模式设备列表、设备子菜单与安装引导

use std::io::{BufRead, Write};

use super::prompt::read_line_from;
use crate::Lang;
use crate::commands;
use crate::i18n::lang;
use crate::print_help;
use crate::run_subcommand;
use crate::viewer::App;
use crate::viewer::regdump;

/// Driver 模式：install 层设备列表 + 设备操作菜单。
pub(super) fn driver_mode<R: BufRead>(reader: &mut R) {
    loop {
        match commands::list_devices(false) {
            Ok(()) => {}
            Err(e) => println!("✗ {e}"),
        }
        println!("\n{}", tr!("--- Driver 模式 ---", "--- Driver mode ---"));
        println!(
            "  [{}] {}（install/uninstall/config/snapshot/转储）",
            tr!("序号", "index"),
            tr!("选择设备", "select device")
        );
        println!("  [q] {}", tr!("回模式选择", "back to mode selection"));
        print!("> ");
        let Some(input) = read_line_from(reader) else {
            break;
        };
        match input.as_str() {
            "q" | "quit" | "exit" => break,
            input => {
                if let Ok(idx) = input.parse::<usize>() {
                    if driver_device_menu(reader, &idx) {
                        break;
                    }
                    continue;
                }
                println!("{}", tr!("未知输入：", "Unknown input: "));
            }
        }
    }
}

/// 设备子菜单（Driver 模式）：install/uninstall/config/snapshot/转储。
///
/// 返回：`true` = 用户按 `q` 回模式选择；`false` = 返回设备列表（b）。
pub(super) fn driver_device_menu<R: BufRead>(reader: &mut R, dev_idx: &usize) -> bool {
    let dev = match resolve_device_ref(*dev_idx) {
        Ok(d) => d,
        Err(e) => {
            println!("✗ {e}");
            return false;
        }
    };
    // 每次进入重新枚举 probe，供注册表转储按 GUID 匹配端点。
    let mut app = App::new();
    app.refresh();
    loop {
        println!(
            "\n--- {} {dev_idx}：{} ---",
            tr!("设备", "Device"),
            dev.name
        );
        println!(
            "  [i] {}  [u] {}  [c] {}  [h] {}",
            tr!("安装", "Install"),
            tr!("卸载", "Uninstall"),
            tr!("配置管理", "Config"),
            tr!("帮助", "Help")
        );
        println!(
            "  [p] {}  [r] {}  [x] {}",
            tr!("快照 diff", "Snapshot diff"),
            tr!("快照恢复", "Snapshot restore"),
            tr!("转储注册表", "Dump registry")
        );
        println!(
            "  [s] {}  [b] {}  [q] {}",
            tr!("状态详情", "Status"),
            tr!("返回列表", "Back to list"),
            tr!("回模式选择", "Back to mode selection")
        );
        print!("> ");
        let Some(input) = read_line_from(reader) else {
            return true;
        };
        match input.as_str() {
            "b" | "" => return false,
            "q" | "quit" | "exit" => return true,
            "h" | "help" | "--help" => {
                print_help();
                println!();
            }
            "i" => install_and_guide(reader, &dev, *dev_idx),
            "u" => match commands::uninstall(&dev.guid, false) {
                Ok(()) => println!("{}", tr!("✓ 卸载完成", "✓ Uninstall complete")),
                Err(e) => {
                    println!("✗ {e}");
                    println!(
                        "   {}: vxapo-cli uninstall -d {}",
                        tr!("子命令对照", "Subcommand"),
                        dev.guid
                    );
                }
            },
            "c" => super::config_menu::config_menu(reader, &dev.guid),
            "p" => match commands::snapshot_diff(&dev.guid) {
                Ok(diff) => println!("{diff}"),
                Err(e) => println!("✗ {e}"),
            },
            "r" => match commands::snapshot_restore(&dev.guid) {
                Ok(()) => println!("{}", tr!("✓ 恢复完成", "✓ Restore complete")),
                Err(e) => println!("✗ {e}"),
            },
            "x" => {
                if let Some(ep) = app
                    .endpoints
                    .iter()
                    .find(|e| e.guid.eq_ignore_ascii_case(&dev.guid))
                {
                    regdump::dump_endpoint(ep);
                } else {
                    println!(
                        "{}",
                        tr!(
                            "✗ 该设备不在 probe 枚举中（GUID 不匹配/非 active）",
                            "✗ Device not found in probe enumeration (GUID mismatch or not active)"
                        )
                    );
                }
            }
            "s" => match commands::show_device_status(&dev_idx.to_string()) {
                Ok(()) => {}
                Err(e) => println!("✗ {e}"),
            },
            input => {
                // 子命令直通：菜单内可直接执行子命令。
                let line = input.trim();
                let line = line
                    .strip_prefix("vxapo-cli")
                    .map(str::trim)
                    .unwrap_or(line);
                let args: Vec<String> = line.split_whitespace().map(|s| s.to_string()).collect();
                if args.is_empty() {
                    let msg = if lang() == Lang::En {
                        format!(
                            "Unknown input (i/u/c/p/r/x/s/b/q/h, or type a subcommand like install -d {dev_idx})"
                        )
                    } else {
                        format!(
                            "未知输入（i/u/c/p/r/x/s/b/q/h，或直接打子命令如 install -d {dev_idx}）"
                        )
                    };
                    println!("{msg}");
                } else {
                    let known = matches!(
                        args[0].as_str(),
                        "install"
                            | "uninstall"
                            | "config"
                            | "snapshot"
                            | "list"
                            | "status"
                            | "help"
                    );
                    if known {
                        let code = run_subcommand(&args);
                        if code != 0 {
                            println!(
                                "  {} {code}。{}",
                                tr!("子命令执行失败（退出码", "Subcommand failed (exit code"),
                                tr!("可用 help 查看用法。", "Use help for usage.")
                            );
                        }
                    } else {
                        let msg = if lang() == Lang::En {
                            format!(
                                "Unknown input: {input} (Supported: i/u/c/p/r/x/s/b/q/h, or type a subcommand like install -d {dev_idx})"
                            )
                        } else {
                            format!(
                                "未知输入：{input}（支持 i/u/c/p/r/x/s/b/q/h，或直接打子命令如 install -d {dev_idx}）"
                            )
                        };
                        println!("{msg}");
                    }
                }
            }
        }
    }
}

/// 安装并引导（交互模式）。
pub(super) fn install_and_guide<R: BufRead>(
    reader: &mut R,
    dev: &commands::DeviceRef,
    dev_idx: usize,
) {
    println!(
        "  {} [{dev_idx}] {}…",
        tr!("正在准备安装到", "Preparing to install to"),
        dev.name
    );

    match commands::preview_install(&dev_idx.to_string()) {
        Ok(preview) => println!("{preview}"),
        Err(e) => println!(
            "⚠ {}：{e}",
            tr!("预览失败（继续安装）", "Preview failed (continuing)")
        ),
    }
    let is_capture = commands::is_capture_endpoint(&dev.guid);
    let mode = commands::detect_install_mode(&dev.guid);
    let mode_name = crate::mode::mode_str(mode);
    println!(
        "  {}",
        if is_capture {
            tr!(
                "安装将把 VxAPO 写入 PreMix 槽位（采集设备不装 PostMix）。",
                "Install will write VxAPO to the PreMix slot (capture devices skip PostMix)."
            )
        } else {
            tr!(
                "安装将把 VxAPO 写入 PreMix+PostMix 槽位。",
                "Install will write VxAPO to the PreMix+PostMix slots."
            )
        }
    );
    println!(
        "  {}{mode_name}",
        tr!("自动探测安装模式：", "Auto-detected install mode: ")
    );

    print!(
        "  {}（y={} / n={} / {}=）> ",
        tr!("保留现有 APO 为子 APO？", "Keep existing APO as child APO?"),
        tr!("保留", "keep"),
        tr!("不保留", "discard"),
        tr!("回车=保留", "Enter=keep")
    );
    let _ = std::io::stdout().flush();
    let Some(keep) = read_line_from(reader) else {
        println!("{}", tr!("已取消。", "Cancelled."));
        return;
    };
    let keep_child = !keep.trim().eq_ignore_ascii_case("n");

    let start_label = if lang() == Lang::En {
        format!("Start install (mode {mode_name})")
    } else {
        format!("开始安装（模式 {mode_name}）")
    };
    print!(
        "  {}？{} / q {} > ",
        start_label,
        tr!("按回车确认", "Press Enter to confirm"),
        tr!("取消", "cancel")
    );
    let _ = std::io::stdout().flush();
    let Some(confirm) = read_line_from(reader) else {
        println!("{}", tr!("已取消。", "Cancelled."));
        return;
    };
    if confirm.trim().eq_ignore_ascii_case("q") {
        println!("{}", tr!("已取消。", "Cancelled."));
        return;
    }

    let no_child = !keep_child;
    match commands::install(&dev.guid, None, no_child, false, false, 180, None) {
        Ok(()) => {
            println!(
                "✓ {}（{mode_name}，{}={keep_child}）。",
                tr!("安装完成", "Install complete"),
                tr!("子 APO 保留", "child APO keep")
            );
            println!("  {}：", tr!("调音", "Tuning"));
            println!("    config set -d {dev_idx} -f .\\config.toml");
            println!("    config show -d {dev_idx}");
        }
        Err(e) => {
            println!("✗ {}：{e}", tr!("安装失败", "Install failed"));
            println!(
                "  {}：install -d {dev_idx} --mode LfxGfx|SfxMfx|SfxEfx [--no-child]",
                tr!(
                    "可在本菜单直接输入带参数重试",
                    "Retry in this menu with parameters"
                )
            );
        }
    }
}

/// 按枚举序号解析设备三元组（交互菜单用，避免每次 resolve 都枚举）。
pub(super) fn resolve_device_ref(idx: usize) -> Result<commands::DeviceRef, String> {
    commands::resolve_device(&idx.to_string())
}
