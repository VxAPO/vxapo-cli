//! tui/config_menu.rs — 配置子菜单（config show / config set）

use std::io::{BufRead, Write};

use super::prompt::read_line_from;
use crate::commands;

/// 配置子菜单：config show / config set。
pub(super) fn config_menu<R: BufRead>(reader: &mut R, guid: &str) {
    loop {
        println!("\n--- {} ---", tr!("配置管理", "Config management"));
        println!(
            "  [s] {}      [e] {}",
            tr!("显示 config.toml", "Show config.toml"),
            tr!("编辑（写文件）", "Edit (write file)")
        );
        println!("  [b] {}", tr!("返回设备菜单", "Back to device menu"));
        print!("> ");
        let Some(input) = read_line_from(reader) else {
            break;
        };
        match input.as_str() {
            "b" | "" => break,
            "s" => match commands::config_show(guid) {
                Ok(()) => {}
                Err(e) => println!("✗ {e}"),
            },
            "e" => {
                print!(
                    "{}> ",
                    tr!(
                        "输入源文件路径（内容将原样写入 config.toml）",
                        "Source file path (content will be written to config.toml)"
                    )
                );
                let _ = std::io::stdout().flush();
                let Some(file) = read_line_from(reader) else {
                    println!("{}", tr!("已取消", "Cancelled"));
                    break;
                };
                if file.trim().is_empty() {
                    println!("{}", tr!("已取消", "Cancelled"));
                } else {
                    match commands::config_set(guid, file.trim(), false) {
                        Ok(()) => println!("{}", tr!("✓ 配置已写入", "✓ Config written")),
                        Err(e) => println!("✗ {e}"),
                    }
                }
            }
            _ => println!("{}（s/e/b）", tr!("未知输入", "Unknown input")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn config_menu_exits_on_eof() {
        let mut reader = Cursor::new(Vec::<u8>::new());
        config_menu(&mut reader, "{00000000-0000-0000-0000-000000000000}");
    }
}
