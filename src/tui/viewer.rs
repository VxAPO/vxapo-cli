//! tui/viewer.rs — 查看模式（probe 枚举与设备详情）

use std::io::BufRead;

use super::prompt::read_line_from;
use crate::Lang;
use crate::i18n::lang;
use crate::viewer::App;
use crate::viewer::display;
use crate::viewer::endpoint;

/// 查看模式：probe 自身全量枚举（active、去重、格式）+ 设备详情诊断。
/// `exit` 返回模式选择。
pub(super) fn viewer_mode<R: BufRead>(reader: &mut R) {
    let mut app = App::new();
    loop {
        app.refresh();
        let title = if lang() == Lang::En {
            format!(
                "--- Viewer mode: built-in enumeration ({} endpoints) ---",
                app.endpoints.len()
            )
        } else {
            format!("--- 查看模式：自研枚举（{} 端点）---", app.endpoints.len())
        };
        println!("\n{title}");
        if app.endpoints.is_empty() {
            println!("{}", tr!("（无音频端点）", "(no audio endpoints)"));
        } else {
            display::print_endpoints(&app.endpoints);
        }
        println!(
            "  [{}] {}  [r] {}  [q] {}",
            tr!("序号", "index"),
            tr!("查看详情", "view details"),
            tr!("刷新", "refresh"),
            tr!("回模式选择", "back to mode selection")
        );
        print!("> ");
        let Some(input) = read_line_from(reader) else {
            break;
        };
        match input.as_str() {
            "q" | "quit" | "exit" => break,
            "r" | "refresh" => continue,
            input => {
                if let Ok(idx) = input.parse::<usize>()
                    && let Some(ep) = app.endpoints.get(idx)
                {
                    if viewer_detail(reader, ep) {
                        break;
                    }
                    continue;
                }
                println!("{}", tr!("未知输入：", "Unknown input: "));
            }
        }
    }
}

/// 设备详情页（查看模式）。返回 true=回模式选择。
pub(super) fn viewer_detail<R: BufRead>(reader: &mut R, ep: &endpoint::Endpoint) -> bool {
    display::print_detail_header(ep);
    println!(
        "  [b] {}  [q] {}",
        tr!("返回列表", "back to list"),
        tr!("回模式选择", "back to mode selection")
    );
    print!("> ");
    matches!(
        read_line_from(reader).as_deref(),
        None | Some("q" | "quit" | "exit")
    )
}
