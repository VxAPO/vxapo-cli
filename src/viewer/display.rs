use super::endpoint::Endpoint;
use crate::knowledge;

/// ANSI 颜色表：`NO_COLOR` 设置或 stdout 非终端时全部为空串。
pub struct Palette {
    pub reset: &'static str,
    pub bold: &'static str,
    pub cyan: &'static str,
    pub green: &'static str,
    pub yellow: &'static str,
    pub magenta: &'static str,
    pub red: &'static str,
    pub gray: &'static str,
}

const COLORED: Palette = Palette {
    reset: "\x1b[0m",
    bold: "\x1b[1m",
    cyan: "\x1b[36m",
    green: "\x1b[32m",
    yellow: "\x1b[33m",
    magenta: "\x1b[35m",
    red: "\x1b[31m",
    gray: "\x1b[90m",
};

const PLAIN: Palette = Palette {
    reset: "",
    bold: "",
    cyan: "",
    green: "",
    yellow: "",
    magenta: "",
    red: "",
    gray: "",
};

/// 按 `NO_COLOR` 环境变量与 stdout 是否终端选择颜色表。
pub fn palette() -> &'static Palette {
    use std::io::IsTerminal;
    let no_color = std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty());
    if no_color || !std::io::stdout().is_terminal() {
        &PLAIN
    } else {
        &COLORED
    }
}

pub fn print_endpoints(endpoints: &[Endpoint]) {
    let p = palette();
    println!(
        "\n{}Found {} endpoints:{}\n",
        p.bold,
        endpoints.len(),
        p.reset
    );
    for ep in endpoints {
        let kind_color = if ep.kind == super::endpoint::EndpointKind::Playback {
            p.cyan
        } else {
            p.green
        };
        let kind_display = format!("{}({kind_color}{}{}){}", p.gray, ep.kind, p.gray, p.reset);
        let (apo_text, apo_color) = classify_apo(ep);

        println!(
            "  {}[{}]{} {} {kind_display} {apo_color}{}{}",
            p.bold, ep.index, p.reset, ep.name, apo_text, p.reset,
        );
    }
}

fn classify_apo(ep: &Endpoint) -> (String, &'static str) {
    let p = palette();
    let sfx = ep.sfx.as_ref().filter(|s| !knowledge::is_system_apo(s));
    let mfx = ep.mfx.as_ref().filter(|s| !knowledge::is_system_apo(s));
    let efx = ep.efx.as_ref().filter(|s| !knowledge::is_system_apo(s));
    let sfx_sys = ep.sfx.is_some() && ep.sfx_is_system;
    let mfx_sys = ep.mfx.is_some() && ep.mfx_is_system;
    let efx_sys = ep.efx.is_some() && ep.efx_is_system;

    let has_third_party = sfx.is_some() || mfx.is_some() || efx.is_some();
    let has_system = sfx_sys || mfx_sys || efx_sys;

    if !has_third_party && !has_system {
        return ("[none]".into(), p.gray);
    }
    if !has_third_party && has_system {
        return ("[Windows default]".into(), p.gray);
    }

    let mut parts = Vec::new();
    if sfx.is_some() {
        parts.push("SFX");
    }
    if mfx.is_some() {
        parts.push("MFX");
    }
    if efx.is_some() {
        parts.push("EFX");
    }

    let label = if parts.is_empty() {
        "[Windows default]".to_string()
    } else {
        format!("[{}]", parts.join(" + "))
    };

    let color = if parts.contains(&"SFX") && (parts.contains(&"EFX") || parts.contains(&"MFX")) {
        p.yellow
    } else {
        p.magenta
    };

    (label, color)
}

pub fn print_detail_header(ep: &Endpoint) {
    let p = palette();
    let kind_color = if ep.kind == super::endpoint::EndpointKind::Playback {
        p.cyan
    } else {
        p.green
    };
    println!(
        "\n{}========================================{}",
        p.bold, p.reset
    );
    println!(" {}{}{}", p.bold, ep.name, p.reset);
    println!(
        "{}========================================{}",
        p.bold, p.reset
    );
    println!("  Index:    {}{}{}", p.bold, ep.index, p.reset);
    println!("  GUID:     {}{}{}", p.gray, ep.guid, p.reset);
    println!("  Type:     {kind_color}{}{}", ep.kind, p.reset);
    println!(
        "  Path:     {}HKLM\\...\\Audio\\{}\\{} {}",
        p.gray,
        ep.kind.reg_path(),
        ep.guid,
        p.reset
    );

    if let (Some(sr), Some(ch), Some(bd)) = (ep.sample_rate, ep.channels, ep.bit_depth)
        && sr > 0
        && ch > 0
        && bd > 0
    {
        let mask_str = ep
            .channel_mask
            .map(|m| format!("0x{m:08x}"))
            .unwrap_or_else(|| "none".to_string());
        println!("  Audio:    {sr} Hz, {ch}ch, {bd}bit, mask={mask_str}");
    }

    if let (Some(ch), Some(mask)) = (ep.channels, ep.channel_mask) {
        let speaker_count = mask.count_ones();
        if speaker_count > 0 && speaker_count != ch as u32 {
            println!(
                "  {}WARNING: mask has {speaker_count} speaker(s) but device reports {ch} channel(s){}",
                p.yellow, p.reset
            );
        }
    }

    let apo_display = |val: &Option<String>, is_system: bool| -> String {
        match val {
            Some(clsid) if is_system => {
                format!("{}{clsid} (system, replaceable){}", p.gray, p.reset)
            }
            Some(clsid) => format!("{}{clsid}{}", p.yellow, p.reset),
            None => format!("{}(none){}", p.gray, p.reset),
        }
    };

    println!("  SFX APO:  {}", apo_display(&ep.sfx, ep.sfx_is_system));
    println!("  MFX APO:  {}", apo_display(&ep.mfx, ep.mfx_is_system));
    println!("  EFX APO:  {}", apo_display(&ep.efx, ep.efx_is_system));

    match ep.endpoint_flags {
        Some(flags) => {
            let sysfx = if flags & 0x01 != 0 {
                format!("{}DISABLED{}", p.red, p.reset)
            } else {
                format!("{}ENABLED{}", p.green, p.reset)
            };
            println!(
                "  SysFX:    {sysfx} {}(AudioEndpoint_Flags=0x{flags:02x}, bit0={}){}",
                p.gray,
                flags & 1,
                p.reset
            );
        }
        None => println!("  SysFX:    {}(not set){}", p.gray, p.reset),
    }

    match ep.disable_enhancements {
        Some(0) | None => println!(
            "  Enhancements: {}ENABLED{} {}(DisableEnhancements not set){}",
            p.green, p.reset, p.gray, p.reset
        ),
        Some(1) => {
            println!(
                "  Enhancements: {}DISABLED{} {}(DisableEnhancements=1){}",
                p.red, p.reset, p.gray, p.reset
            )
        }
        Some(v) => println!(
            "  Enhancements: {}UNKNOWN{} {}(DisableEnhancements={v}){}",
            p.yellow, p.reset, p.gray, p.reset
        ),
    }

    println!(
        "{}========================================{}",
        p.bold, p.reset
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::viewer::endpoint::EndpointKind;

    fn endpoint() -> Endpoint {
        Endpoint {
            index: 0,
            guid: "{00000000-0000-0000-0000-000000000000}".into(),
            name: "Spk".into(),
            kind: EndpointKind::Playback,
            sfx: None,
            mfx: None,
            efx: None,
            sfx_is_system: false,
            mfx_is_system: false,
            efx_is_system: false,
            sample_rate: None,
            channels: None,
            bit_depth: None,
            channel_mask: None,
            endpoint_flags: None,
            disable_enhancements: None,
        }
    }

    #[test]
    fn classify_apo_labels_none_and_windows_default() {
        let ep = endpoint();
        assert_eq!(classify_apo(&ep).0, "[none]");
        let mut ep = endpoint();
        ep.sfx = Some(crate::knowledge::clsid::SYSTEM_APO_CLSIDS[0].to_string());
        ep.sfx_is_system = true;
        assert_eq!(classify_apo(&ep).0, "[Windows default]");
    }

    #[test]
    fn classify_apo_lists_third_party_slots() {
        let mut ep = endpoint();
        ep.sfx = Some("{11111111-1111-1111-1111-111111111111}".to_string());
        ep.efx = Some("{22222222-2222-2222-2222-222222222222}".to_string());
        assert_eq!(classify_apo(&ep).0, "[SFX + EFX]");
    }

    #[test]
    fn palette_is_plain_when_no_color_set() {
        // 测试进程 stdout 非终端（被捕获），palette 应返回空颜色串。
        let p = palette();
        assert_eq!(p.reset, "");
        assert_eq!(p.bold, "");
    }
}
