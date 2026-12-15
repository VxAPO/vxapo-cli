//! tui/mod.rs — 交互式菜单（语言选择 / 端点浏览 / 驱动面板 / 安装引导）

mod config_menu;
mod driver;
mod prompt;
mod viewer;

use std::io::BufRead;

use crate::Lang;
use crate::i18n::set_lang;
use prompt::read_line_from;

/// 选择界面语言；EOF 返回 `false`（调用方直接退出交互模式）。
pub(super) fn choose_language<R: BufRead>(reader: &mut R) -> bool {
    println!("VxAPO CLI");
    println!("================================\n");
    println!("Select language / 选择语言:");
    println!("  [1] English");
    println!("  [2] 中文");
    print!("> ");
    match read_line_from(reader) {
        Some(input) if input == "1" => set_lang(Lang::En),
        Some(_) => set_lang(Lang::Zh),
        None => return false,
    }
    println!();
    true
}

/// 模式选择层：1 查看模式 / 2 Driver 模式 / q 退出。
pub(super) fn interactive() {
    let stdin = std::io::stdin();
    let mut reader = stdin.lock();
    interactive_with(&mut reader);
}

/// 交互模式主循环（可注入 reader，供单元测试验证 EOF 退出）。
pub(super) fn interactive_with<R: BufRead>(reader: &mut R) {
    if !choose_language(reader) {
        println!("{}", tr!("再见。", "Goodbye."));
        return;
    }

    println!(
        "{}",
        tr!(
            "VxAPO CLI — 音频处理调试工具",
            "VxAPO CLI - audio processing debug tool"
        )
    );
    println!("================================\n");

    loop {
        println!("{}", tr!("--- 选择模式 ---", "--- Select mode ---"));
        println!(
            "  [1] {}",
            tr!(
                "查看模式：自研枚举 + 槽位/格式/增强诊断（probe 自身能力）",
                "Viewer mode: built-in enumeration + slot/format/enhancement diagnostics"
            )
        );
        println!(
            "  [2] {}",
            tr!(
                "Driver 模式：安装/卸载/配置/快照（install 层）",
                "Driver mode: install/uninstall/config/snapshot"
            )
        );
        println!("  [q] {}", tr!("退出", "Quit"));
        print!("> ");
        let Some(input) = read_line_from(reader) else {
            break;
        };
        match input.as_str() {
            "1" => viewer::viewer_mode(reader),
            "2" => driver::driver_mode(reader),
            "q" | "quit" | "exit" => break,
            _ => println!(
                "{}",
                tr!("未知输入（1 / 2 / q）", "Unknown input (1 / 2 / q)")
            ),
        }
    }
    println!("{}", tr!("再见。", "Goodbye."));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn interactive_exits_when_stdin_closes_before_language_choice() {
        let mut reader = Cursor::new(Vec::<u8>::new());
        interactive_with(&mut reader);
    }

    #[test]
    fn interactive_exits_on_eof_at_mode_selection() {
        let mut reader = Cursor::new(b"2\n".to_vec());
        // 语言选中文，模式层立即 EOF → 退出。
        interactive_with(&mut reader);
    }

    #[test]
    fn viewer_mode_exits_on_eof() {
        let mut reader = Cursor::new(Vec::<u8>::new());
        viewer::viewer_mode(&mut reader);
    }

    #[test]
    fn driver_mode_exits_on_eof() {
        let mut reader = Cursor::new(Vec::<u8>::new());
        driver::driver_mode(&mut reader);
    }
}
