use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    Zh,
    En,
}

static LANG: OnceLock<Lang> = OnceLock::new();

pub fn set_lang(lang: Lang) {
    let _ = LANG.set(lang);
}

pub fn lang() -> Lang {
    *LANG.get().unwrap_or(&Lang::Zh)
}

pub fn tr<'a>(zh: &'a str, en: &'a str) -> &'a str {
    if lang() == Lang::En { en } else { zh }
}

/// 解析语言代码：`zh`/`zh-cn`/`zh_cn` → 中文；`en`/`en-us`/`en_us` → 英文。
pub fn parse_lang(value: &str) -> Option<Lang> {
    let v = value.trim().to_ascii_lowercase().replace('_', "-");
    match v.as_str() {
        "zh" | "zh-cn" | "zh-hans" | "cn" => Some(Lang::Zh),
        "en" | "en-us" | "en-gb" => Some(Lang::En),
        _ => None,
    }
}

/// 启动时按显式参数 / 环境变量设置语言；未指定保持默认中文。
pub fn init_lang(explicit: Option<&str>, env: Option<&str>) -> Result<(), String> {
    if let Some(v) = explicit {
        let parsed = parse_lang(v).ok_or_else(|| format!("不支持的语言：{v}（可用 zh / en）"))?;
        set_lang(parsed);
        return Ok(());
    }
    if let Some(v) = env
        && let Some(parsed) = parse_lang(v)
    {
        set_lang(parsed);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_lang_accepts_common_codes() {
        assert_eq!(parse_lang("zh"), Some(Lang::Zh));
        assert_eq!(parse_lang("ZH_CN"), Some(Lang::Zh));
        assert_eq!(parse_lang("en"), Some(Lang::En));
        assert_eq!(parse_lang("en-US"), Some(Lang::En));
        assert_eq!(parse_lang("fr"), None);
        assert_eq!(parse_lang(""), None);
    }
}
