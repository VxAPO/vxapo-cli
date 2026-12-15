//! args/dispatch.rs — 子命令参数解析与分发（install / stale / config / snapshot / effects）

use super::parser::ArgParser;
use crate::commands;

/// `stale list` / `stale migrate` / `stale cleanup` 参数解析。
pub(crate) fn run_stale(args: &[String], json: bool) -> Result<(), String> {
    let sub = args.first().map(String::as_str).unwrap_or("list");
    match sub {
        "list" => commands::stale_list(json),
        "migrate" => {
            let p = ArgParser::new(
                &args[1..],
                &[
                    ("--from", &["-f"][..]),
                    ("--to", &["-t"][..]),
                    ("--config-from", &[][..]),
                    ("--snapshot-from", &[][..]),
                ],
                &[],
            );
            let (from, to) = (p.value("--from"), p.value("--to"));
            if from.is_empty() || to.is_empty() {
                return Err(
                    "stale migrate 用法：vxapo-cli stale migrate --from <oldGuid> --to <newGuid> [--config-from <guid>] [--snapshot-from <guid>]"
                        .to_string(),
                );
            }
            commands::stale_migrate(
                &from,
                &to,
                p.get("--config-from"),
                p.get("--snapshot-from"),
                json,
            )
        }
        // cleanup / fix-acl 参数形状相同（`-d <guid>` 或裸 `<guid>`），合并解析。
        sub @ ("cleanup" | "fix-acl") => {
            let p = ArgParser::new(&args[1..], &[("-d", &["--device"][..])], &[]);
            let guid = p
                .get("-d")
                .or_else(|| p.positional())
                .unwrap_or_default()
                .to_string();
            if guid.is_empty() {
                return Err(format!("stale {sub} 用法：vxapo-cli stale {sub} -d <guid>"));
            }
            if sub == "cleanup" {
                commands::stale_cleanup(&guid, json)
            } else {
                commands::stale_fix_acl(&guid, json)
            }
        }
        _ => Err(format!(
            "未知 stale 子命令：{sub}（可用 list / migrate / cleanup / fix-acl）"
        )),
    }
}

/// 解析 install 参数：`-d <device> [--mode X] [--no-child] [--verify] [--timeout=<sec>]`。
pub(crate) fn parse_install(
    args: &[String],
) -> (String, Option<String>, bool, bool, u64, Option<String>) {
    let p = ArgParser::new(
        args,
        &[
            ("-d", &["--device"][..]),
            ("--mode", &[][..]),
            ("--timeout", &[][..]),
            ("--progress-file", &[][..]),
        ],
        &[("--no-child", &[][..]), ("--verify", &[][..])],
    );
    (
        p.value("-d"),
        p.get("--mode").map(str::to_string),
        p.flag("--no-child"),
        p.flag("--verify"),
        p.get("--timeout")
            .and_then(|v| v.parse().ok())
            .unwrap_or(180),
        p.get("--progress-file").map(str::to_string),
    )
}

/// config 子命令：`config set -d <device> -f <file>` / `config show -d <device>`。
pub(crate) fn run_config(args: &[String], json: bool) -> Result<(), String> {
    let sub = args.first().map(|s| s.as_str()).unwrap_or("");
    if sub == "convert" {
        let src = args.get(1).map(|s| s.as_str()).unwrap_or("");
        if src.is_empty() {
            return Err(
                "config convert 需要源文件：vxapo-cli config convert <old.txt> [out.toml]"
                    .to_string(),
            );
        }
        return commands::config_convert(src, args.get(2).map(|s| s.as_str()), json);
    }
    let (guid, file) = parse_device_file(&args[1..]);
    match sub {
        "set" => {
            if guid.is_empty() {
                return Err("config set 需要 -d <device>（{GUID} 或 list 序号）".to_string());
            }
            if file.is_empty() {
                Err("config set 需要 -f <file>".to_string())
            } else {
                commands::config_set(&guid, &file, json)
            }
        }
        "show" => {
            if guid.is_empty() {
                return Err("config show 需要 -d <device>（{GUID} 或 list 序号）".to_string());
            }
            commands::config_show_impl(&guid, json, None)
        }
        _ => Err("config 子命令：set / show / convert".to_string()),
    }
}

/// snapshot 子命令：`snapshot diff -d <device>` / `snapshot restore -d <device>`。
///
/// `<device>` 支持 `{GUID}` 或枚举序号（与 install/uninstall 一致：序号先
/// resolve_device 转 GUID；`{GUID}` 原样传给底层）。
pub(crate) fn run_snapshot(args: &[String], json: bool) -> Result<(), String> {
    let sub = args.first().map(|s| s.as_str()).unwrap_or("");
    let (dev_ref, _) = parse_device_file(&args[1..]);
    if dev_ref.is_empty() {
        return Err("snapshot 需要 -d <device>（{GUID} 或 list 序号）".to_string());
    }
    // 序号 → GUID（install/uninstall 同款 resolve；{GUID} 直接通过）。
    let dev = commands::resolve_device(&dev_ref)?;
    let guid = dev.guid;
    match sub {
        "diff" | "changes" => {
            if json {
                commands::snapshot_diff_json(&guid)
            } else {
                let diff = commands::snapshot_diff(&guid)?;
                println!("{diff}");
                Ok(())
            }
        }
        "restore" => commands::snapshot_restore(&guid),
        "create" | "baseline" => commands::snapshot_device(&guid, false),
        _ => Err("snapshot 子命令：diff / restore / create".to_string()),
    }
}

/// 解析 `-d <device> [-f <file>]`。
pub(crate) fn parse_device_file(args: &[String]) -> (String, String) {
    let p = ArgParser::new(
        args,
        &[("-d", &["--device"][..]), ("-f", &["--file"][..])],
        &[],
    );
    (p.value("-d"), p.value("-f"))
}

/// `effects` 子命令：`effects schema [--json]`（参数表透传，见 `commands::effects_schema`）。
pub(crate) fn run_effects(args: &[String], json: bool) -> Result<(), String> {
    match args.first().map(String::as_str) {
        Some("schema") => commands::effects_schema(json),
        other => Err(format!(
            "未知 effects 子命令：{}（可用 schema）",
            other.unwrap_or("")
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn argv(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn install_parse_smoke() {
        let (dev, mode, no_child, verify, timeout, progress) = parse_install(&argv(&[
            "-d",
            "DEV",
            "--mode",
            "SfxMfx",
            "--no-child",
            "--verify",
            "--timeout=300",
            "--progress-file",
            r"C:\tmp\p.json",
        ]));
        assert_eq!(dev, "DEV");
        assert_eq!(mode.as_deref(), Some("SfxMfx"));
        assert!(no_child && verify);
        assert_eq!(timeout, 300);
        assert_eq!(progress.as_deref(), Some(r"C:\tmp\p.json"));
    }

    #[test]
    fn install_timeout_defaults_and_invalid_value_falls_back() {
        let (_, _, _, _, timeout, _) = parse_install(&argv(&["-d", "DEV"]));
        assert_eq!(timeout, 180);
        let (_, _, _, _, timeout, _) = parse_install(&argv(&["-d", "DEV", "--timeout", "abc"]));
        assert_eq!(timeout, 180);
    }

    #[test]
    fn device_file_parse_smoke() {
        let (dev, file) = parse_device_file(&argv(&["-d", "DEV", "-f", "cfg.toml"]));
        assert_eq!((dev.as_str(), file.as_str()), ("DEV", "cfg.toml"));
    }

    #[test]
    fn config_missing_device_reports_usage() {
        let err = run_config(&argv(&["show"]), false).unwrap_err();
        assert!(err.contains("config show 需要 -d"), "{err}");
        let err = run_config(&argv(&["set", "-f", "cfg.toml"]), false).unwrap_err();
        assert!(err.contains("config set 需要 -d"), "{err}");
    }

    #[test]
    fn snapshot_diff_with_missing_device_reports_usage() {
        let err = run_snapshot(&argv(&["diff", "-d", "--verify"]), false).unwrap_err();
        assert!(err.contains("snapshot 需要 -d"), "{err}");
    }

    #[test]
    fn effects_unknown_subcommand_reports_error() {
        let err = run_effects(&argv(&["bogus"]), false).unwrap_err();
        assert!(err.contains("未知 effects 子命令"), "{err}");
    }
}
