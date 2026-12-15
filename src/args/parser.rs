//! args/parser.rs — 选项解析器（`-x` / `--long <value>` / `--long=<value>` / 布尔开关）

/// 极简选项解析器：把 `-x` / `--long <value>` / `--long=<value>` / 布尔开关统一成查表。
///
/// 不引入 clap：交互式 TUI 与本层手写解析耦合浅，这里只需消除四处重复的 while 循环。
/// 未知选项按既有行为忽略（保持宽容），非 `-` 开头者按顺序收进位置参数。
pub(crate) struct ArgParser {
    /// `(主名, 值)`；布尔开关的值为空串。同名多次出现时保留最后一次。
    opts: Vec<(String, String)>,
    positional: Vec<String>,
}

impl ArgParser {
    /// `valued`：需要吞掉下一个参数的选项，`(主名, 别名)`；`flags`：布尔开关。
    pub(crate) fn new(
        argv: &[String],
        valued: &[(&str, &[&str])],
        flags: &[(&str, &[&str])],
    ) -> Self {
        let mut opts = Vec::new();
        let mut positional = Vec::new();
        let mut i = 0;
        while i < argv.len() {
            let arg = argv[i].as_str();
            // `--name=value` 拆成 `--name` + `value`。
            let (head, inline) = match arg.split_once('=') {
                Some((h, v)) => (h, Some(v.to_string())),
                None => (arg, None),
            };
            let valued_hit = valued
                .iter()
                .find(|(name, aliases)| head == *name || aliases.contains(&head))
                .map(|(name, _)| *name);
            let flag_hit = flags
                .iter()
                .find(|(name, aliases)| head == *name || aliases.contains(&head))
                .map(|(name, _)| *name);
            match (valued_hit, flag_hit) {
                (Some(name), _) => {
                    let value = match inline {
                        Some(v) => v,
                        // 缺值（选项是最后一个参数）或下一参数是另一个选项（以 `-` 开头且非数值）
                        // → 空串，不 panic、也不吞掉别的选项。
                        None => match argv.get(i + 1) {
                            Some(v) if !looks_like_option(v) => {
                                i += 1;
                                v.clone()
                            }
                            _ => String::new(),
                        },
                    };
                    opts.push((name.to_string(), value));
                }
                (None, Some(name)) => opts.push((name.to_string(), String::new())),
                (None, None) => {
                    if !arg.starts_with('-') {
                        positional.push(arg.to_string());
                    }
                }
            }
            i += 1;
        }
        ArgParser { opts, positional }
    }

    /// 取选项值（未出现或值为空 → `None`）。
    pub(crate) fn get(&self, name: &str) -> Option<&str> {
        self.opts
            .iter()
            .rev()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
            .filter(|v| !v.is_empty())
    }

    /// 取选项值（缺省空串）。
    pub(crate) fn value(&self, name: &str) -> String {
        self.get(name).unwrap_or_default().to_string()
    }

    /// 布尔开关是否出现。
    pub(crate) fn flag(&self, name: &str) -> bool {
        self.opts.iter().any(|(k, _)| k == name)
    }

    /// 首个位置参数（裸设备引用等）。
    pub(crate) fn positional(&self) -> Option<&str> {
        self.positional.first().map(String::as_str)
    }
}

/// 下一参数是否像另一个选项：以 `-` 开头且不是数值（负号开头的数值仍算值）。
fn looks_like_option(arg: &str) -> bool {
    if !arg.starts_with('-') {
        return false;
    }
    arg.parse::<f64>().is_err()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn argv(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn valued_option_accepts_short_long_and_inline_forms() {
        for input in [
            vec!["-d", "DEV"],
            vec!["--device", "DEV"],
            vec!["--device=DEV"],
        ] {
            let p = ArgParser::new(&argv(&input), &[("-d", &["--device"][..])], &[]);
            assert_eq!(p.get("-d"), Some("DEV"), "{input:?}");
        }
    }

    #[test]
    fn last_occurrence_wins() {
        let p = ArgParser::new(&argv(&["-d", "A", "-d", "B"]), &[("-d", &[][..])], &[]);
        assert_eq!(p.get("-d"), Some("B"));
    }

    #[test]
    fn flags_do_not_consume_values() {
        let p = ArgParser::new(
            &argv(&["-d", "DEV", "--verify", "--no-child"]),
            &[("-d", &[][..])],
            &[("--verify", &[][..]), ("--no-child", &[][..])],
        );
        assert_eq!(p.get("-d"), Some("DEV"));
        assert!(p.flag("--verify") && p.flag("--no-child"));
        assert!(!p.flag("--mode"));
    }

    #[test]
    fn positional_keeps_first_bare_argument_and_unknown_options_ignored() {
        let p = ArgParser::new(&argv(&["GUID", "--bogus", "extra"]), &[], &[]);
        assert_eq!(p.positional(), Some("GUID"));
    }

    #[test]
    fn missing_value_yields_none_not_panic() {
        let p = ArgParser::new(&argv(&["-d"]), &[("-d", &[][..])], &[]);
        assert_eq!(p.get("-d"), None);
    }

    #[test]
    fn valued_option_does_not_swallow_next_option() {
        let p = ArgParser::new(
            &argv(&["-d", "--verify"]),
            &[("-d", &[][..])],
            &[("--verify", &[][..])],
        );
        assert_eq!(p.get("-d"), None);
        assert!(p.flag("--verify"));
    }

    #[test]
    fn valued_option_accepts_negative_number() {
        let p = ArgParser::new(&argv(&["--timeout", "-1"]), &[("--timeout", &[][..])], &[]);
        assert_eq!(p.get("--timeout"), Some("-1"));
    }
}
