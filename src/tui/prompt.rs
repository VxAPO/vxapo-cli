//! tui/prompt.rs — 交互输入读取与 EOF 处理

use std::io::{BufRead, Write};

use crate::Lang;
use crate::i18n::lang;

/// 读一行输入（trim 后返回）；EOF 或读取失败返回 `None`。
///
/// 所有菜单在 `None` 时返回上一级；`interactive_with` 收到 `None` 即退出并打印 Goodbye。
pub(super) fn read_line_from<R: BufRead>(reader: &mut R) -> Option<String> {
    // flush 失败不影响读取（stdout 已关闭时也没有可写的提示）。
    let _ = std::io::stdout().flush();
    let mut input = String::new();
    match reader.read_line(&mut input) {
        Ok(0) => None,
        Ok(_) => Some(input.trim().to_string()),
        Err(e) => {
            if lang() == Lang::En {
                eprintln!("✗ Failed to read input: {e}");
            } else {
                eprintln!("✗ 读取输入失败：{e}");
            }
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn read_line_from_returns_none_at_eof() {
        let mut reader = Cursor::new(Vec::<u8>::new());
        assert_eq!(read_line_from(&mut reader), None);
    }

    #[test]
    fn read_line_from_trims_and_then_reports_eof() {
        let mut reader = Cursor::new(b"  q  \n".to_vec());
        assert_eq!(read_line_from(&mut reader).as_deref(), Some("q"));
        assert_eq!(read_line_from(&mut reader), None);
    }
}
