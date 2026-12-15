//! commands/convert/txt.rs — EAPO txt → TOML 转换纯函数

use crate::i18n::{Lang, lang};

/// 把旧 EAPO 风格 txt 转换为 config.toml 文本。
///
/// 支持 GraphicEQ / Preamp / Wide / AuralEnhancer / Reverb / Maximizer /
/// LoudnessCorrection；不支持的命令跳过并提示手动迁移。
pub(crate) fn convert_txt_to_toml(text: &str) -> Result<String, String> {
    let mut out = String::from("version = 1\n\n");
    for (lineno, line) in text.lines().enumerate() {
        let lineno = lineno + 1;
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((cmd, rest)) = line.split_once(':') else {
            if lang() == Lang::En {
                println!("⚠ Skipping unrecognized line: {line}");
            } else {
                println!("⚠ 跳过无法识别的行：{line}");
            }
            continue;
        };
        let cmd = cmd.trim();
        let rest = rest.trim();
        match cmd.to_ascii_lowercase().as_str() {
            "graphiceq" => {
                if rest.is_empty() {
                    if lang() == Lang::En {
                        println!("⚠ GraphicEQ: empty parameters skipped");
                    } else {
                        println!("⚠ GraphicEQ: 空参数跳过");
                    }
                    continue;
                }
                let mut bands = Vec::new();
                for seg in rest.split(';') {
                    let seg = seg.trim();
                    if seg.is_empty() {
                        continue;
                    }
                    let mut it = seg.split_whitespace();
                    let (f, g) = match (it.next(), it.next()) {
                        (Some(f), Some(g)) => (f, g),
                        _ => {
                            if lang() == Lang::En {
                                return Err(format!("Invalid GraphicEQ segment: '{seg}'"));
                            } else {
                                return Err(format!("GraphicEQ 段无效：'{seg}'"));
                            }
                        }
                    };
                    let f: f32 = f
                        .replace(',', ".")
                        .parse()
                        .map_err(|_| format!("第 {lineno} 行：频率无效：{f}"))?;
                    let g: f32 = g
                        .replace(',', ".")
                        .parse()
                        .map_err(|_| format!("第 {lineno} 行：增益无效：{g}"))?;
                    if !f.is_finite() || !g.is_finite() {
                        return Err(format!("第 {lineno} 行：GraphicEQ 数值非有限数：{f} {g}"));
                    }
                    bands.push((f, g));
                }
                if !(1..=31).contains(&bands.len()) {
                    return Err(format!(
                        "第 {lineno} 行：GraphicEQ 转换后 {} 段，PEQ 要求 1-31 段（请手动调整曲线）",
                        bands.len()
                    ));
                }
                out.push_str("[[effects]]\ntype = \"peq\"\n");
                for (f, g) in &bands {
                    out.push_str(&format!(
                        "[[effects.bands]]\nfc = {f}\ngain_db = {g}\nq = 1.0\n"
                    ));
                }
                out.push('\n');
            }
            "preamp" => {
                let db = rest
                    .split_whitespace()
                    .next()
                    .ok_or_else(|| format!("第 {lineno} 行：Preamp 参数无效"))?;
                let db = parse_finite_number(db, lineno, "Preamp gain")?;
                if !(-120.0..=48.0).contains(&db) {
                    return Err(format!(
                        "第 {lineno} 行：Preamp gain {db} 超出范围 [-120, 48]"
                    ));
                }
                out.push_str(&format!(
                    "[[effects]]\ntype = \"preamp\"\ngain_db = {db}\n\n"
                ));
            }
            "wide" => {
                let kv = parse_kv(rest)?;
                // 当前 Wide 模型只接受 gain/air/side_itd/crossover_hz。
                // 旧 EAPO 的 Intensity 映射到 gain（0..1）；surround 与 Mix 无对应键，跳过并提示。
                let raw_gain = kv
                    .get("intensity")
                    .or_else(|| kv.get("gain"))
                    .ok_or_else(|| format!("第 {lineno} 行：Wide 缺少 Intensity/Gain"))?;
                let gain = parse_finite_number(raw_gain, lineno, "Wide intensity")?;
                if !(0.0..=1.0).contains(&gain) {
                    return Err(format!(
                        "第 {lineno} 行：Wide intensity {gain} 超出范围 [0, 1]"
                    ));
                }
                out.push_str("[[effects]]\ntype = \"wide\"\n");
                out.push_str(&format!("gain = {gain}\n"));
                for (src_key, dst_key) in [("air", "air"), ("sideitd", "side_itd")] {
                    if let Some(v) = kv.get(src_key) {
                        let n = parse_finite_number(v, lineno, "Wide parameter")?;
                        if !(0.0..=1.0).contains(&n) {
                            return Err(format!(
                                "第 {lineno} 行：Wide {src_key} {n} 超出范围 [0, 1]"
                            ));
                        }
                        out.push_str(&format!("{dst_key} = {n}\n"));
                    }
                }
                if let Some(v) = kv.get("crossover") {
                    let n = parse_finite_number(v, lineno, "Wide crossover")?;
                    if !(200.0..=1000.0).contains(&n) {
                        return Err(format!(
                            "第 {lineno} 行：Wide crossover {n} 超出范围 [200, 1000]"
                        ));
                    }
                    out.push_str(&format!("crossover_hz = {n}\n"));
                }
                if let Some(v) = kv.get("surround") {
                    let n = parse_finite_number(v, lineno, "Wide surround")?;
                    println!(
                        "⚠ 第 {lineno} 行：Wide surround={n} 无对应参数，已跳过（可改用 air / side_itd）"
                    );
                }
                if let Some(v) = kv.get("mix") {
                    let n = parse_finite_number(v, lineno, "Wide mix")?;
                    println!("⚠ 第 {lineno} 行：Wide mix={n} 无对应参数，已跳过");
                }
                out.push('\n');
            }
            "auralenhancer" => {
                let kv = parse_kv(rest)?;
                out.push_str("[[effects]]\ntype = \"aural\"\n");
                write_mapped(
                    &mut out,
                    &kv,
                    lineno,
                    &[
                        ("tunehz", "tune_hz"),
                        ("drive", "drive"),
                        ("odd", "odd"),
                        ("even", "even"),
                        ("wet", "wet"),
                        ("dry", "dry"),
                    ],
                )?;
                out.push('\n');
            }
            "reverb" => {
                let kv = parse_kv(rest)?;
                out.push_str("[[effects]]\ntype = \"reverb\"\n");
                write_mapped(
                    &mut out,
                    &kv,
                    lineno,
                    &[
                        ("roomsize", "room_size"),
                        ("decay", "decay"),
                        ("damping", "damping"),
                        ("bandwidth", "bandwidth"),
                        ("density", "density"),
                        ("lat5", "lat5"),
                        ("lat6", "lat6"),
                        ("predelay", "pre_delay_ms"),
                        ("motionrate", "motion_rate"),
                        ("motiondepth", "motion_depth_ms"),
                        ("wet", "wet"),
                        ("dry", "dry"),
                    ],
                )?;
                out.push('\n');
            }
            "maximizer" => {
                // 当前模型名是 `compressor`（旧名 maximizer/leveler 由 driver 侧兜底映射）。
                // EAPO Maximizer 的 gain_boost/max_output/target/lookahead/dither/release
                // 在新模型里没有对应参数（释放固定自动），转换时丢弃并提示。
                let kv = parse_kv(rest)?;
                out.push_str("[[effects]]\ntype = \"compressor\"\n");
                write_mapped(&mut out, &kv, lineno, &[("wet", "wet"), ("dry", "dry")])?;
                out.push('\n');
                if [
                    "gainboost",
                    "maxoutput",
                    "target",
                    "lookahead",
                    "dither",
                    "release",
                ]
                .iter()
                .any(|k| kv.contains_key(*k))
                {
                    if lang() == Lang::En {
                        println!(
                            "⚠ Maximizer: mapped to `compressor`; gain_boost/max_output/target/lookahead/dither are no longer supported, release is always automatic — all were dropped"
                        );
                    } else {
                        println!(
                            "⚠ Maximizer：已映射为 compressor；gain_boost/max_output/target/lookahead/dither 不再支持、release 固定为自动释放，均已丢弃"
                        );
                    }
                }
            }
            "loudnesscorrection" => {
                let mut it = rest.split_whitespace();
                let phon = it
                    .next()
                    .ok_or_else(|| format!("第 {lineno} 行：LoudnessCorrection 缺少 phon"))?;
                let phon = parse_finite_number(phon, lineno, "LoudnessCorrection phon")?;
                if !(0.0..=120.0).contains(&phon) {
                    return Err(format!(
                        "第 {lineno} 行：LoudnessCorrection phon {phon} 超出范围 [0, 120]"
                    ));
                }
                let reference = it.next().unwrap_or("80");
                let reference =
                    parse_finite_number(reference, lineno, "LoudnessCorrection reference")?;
                if !(0.0..=120.0).contains(&reference) {
                    return Err(format!(
                        "第 {lineno} 行：LoudnessCorrection reference {reference} 超出范围 [0, 120]"
                    ));
                }
                out.push_str(&format!(
                    "[[effects]]\ntype = \"loudness\"\nphon = {phon}\nreference_phon = {reference}\n\n"
                ));
            }
            other => {
                if lang() == Lang::En {
                    println!(
                        "⚠ Command {other}: no longer supported, skipped (please migrate manually)"
                    );
                } else {
                    println!("⚠ 命令 {other}: 不再支持，跳过（请手动迁移）");
                }
            }
        }
    }
    Ok(out)
}

/// 解析 `Key Value [unit]` 对（键小写，单位跳过）。
pub(super) fn parse_kv(rest: &str) -> Result<std::collections::HashMap<String, String>, String> {
    let toks: Vec<&str> = rest.split_whitespace().collect();
    let mut map = std::collections::HashMap::new();
    let mut i = 0;
    while i < toks.len() {
        let key = toks[i].to_ascii_lowercase();
        let Some(&val) = toks.get(i + 1) else {
            break;
        };
        i += 2;
        map.insert(key, val.to_string());
        if toks.get(i).is_some_and(|t| {
            t.eq_ignore_ascii_case("hz")
                || t.eq_ignore_ascii_case("db")
                || t.eq_ignore_ascii_case("ms")
        }) {
            i += 1;
        }
    }
    Ok(map)
}

/// 按键映射表写出 `dst = value`，值必须是有限 f32。
pub(super) fn write_mapped(
    out: &mut String,
    kv: &std::collections::HashMap<String, String>,
    lineno: usize,
    map: &[(&str, &str)],
) -> Result<(), String> {
    for (k, dst) in map {
        if let Some(v) = kv.get(*k) {
            let n = parse_finite_number(v, lineno, dst)?;
            out.push_str(&format!("{dst} = {n}\n"));
        }
    }
    Ok(())
}

/// 解析有限 f32（支持逗号小数）；失败时错误信息带源行号（`lineno == 0` 表示无行号）。
pub(super) fn parse_finite_number(raw: &str, lineno: usize, what: &str) -> Result<f32, String> {
    let parsed: f32 = raw.replace(',', ".").parse().map_err(|_| {
        if lineno > 0 {
            format!("第 {lineno} 行：{what} 不是数值：{raw}")
        } else {
            format!("{what} 不是数值：{raw}")
        }
    })?;
    if !parsed.is_finite() {
        return Err(if lineno > 0 {
            format!("第 {lineno} 行：{what} 非有限数：{raw}")
        } else {
            format!("{what} 非有限数：{raw}")
        });
    }
    Ok(parsed)
}
