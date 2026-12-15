//! commands/convert.rs — 配置文件读写与 EAPO txt → TOML 转换

use super::*;

/// config set：源文件内容原样写入 per-device config.toml。
pub fn config_set(device_ref: &str, file: &str, json: bool) -> Result<(), String> {
    let dev = resolve_device(device_ref)?;
    let src = std::fs::read_to_string(file).map_err(|e| {
        if lang() == Lang::En {
            format!("Failed to read source file {file}: {e}")
        } else {
            format!("读取源文件失败：{file}：{e}")
        }
    })?;
    let path = device_config_path(&dev.guid);
    if let Some(parent) = Path::new(&path).parent() {
        std::fs::create_dir_all(parent).map_err(|e| {
            if lang() == Lang::En {
                format!("Failed to create config directory: {e}")
            } else {
                format!("创建配置目录失败：{e}")
            }
        })?;
    }
    std::fs::write(&path, &src).map_err(|e| {
        if lang() == Lang::En {
            format!("Failed to write config: {e}")
        } else {
            format!("写入 config 失败：{e}")
        }
    })?;
    if !json {
        if lang() == Lang::En {
            println!("✓ Config written ({} bytes), reading back...", src.len());
        } else {
            println!("✓ config 已写入（{} 字节），读回校验中…", src.len());
        }
    }
    config_show_impl(&dev.guid, false, Some(true))?;
    if json {
        println!(
            "{}",
            CliOk::new(&dev.guid, tr("config 已写入", "config written")).to_json()
        );
    }
    Ok(())
}

/// config show：读回文件并打印（文件级读回验证，不解析 TOML）。
pub fn config_show(device_ref: &str) -> Result<(), String> {
    config_show_impl(device_ref, false, None)
}

/// config show 实现：`json=true` 时输出 `{path, content}`；`quiet=true` 时只做读回校验。
pub(crate) fn config_show_impl(
    device_ref: &str,
    json: bool,
    quiet: Option<bool>,
) -> Result<(), String> {
    let dev = resolve_device(device_ref)?;
    let path = device_config_path(&dev.guid);
    let content = match std::fs::read_to_string(&path) {
        Ok(c) => c,
        Err(_) => {
            if lang() == Lang::En {
                return Err("Not configured: config.toml does not exist (use config set -f <file> to write it)".to_string());
            } else {
                return Err(
                    "未配置：config.toml 不存在（可用 config set -f <file> 写入）".to_string(),
                );
            }
        }
    };
    if json {
        println!("{}", serde_json::json!({"path": path, "content": content}));
        return Ok(());
    }
    if quiet.unwrap_or(false) {
        return Ok(());
    }
    println!("--- config.toml ({path}) ---");
    println!("{content}");
    // 读回一致性验证（config show 读回验证，文件级；不解析 DSP 语义）。
    if lang() == Lang::En {
        println!("✓ File read back successfully ({} bytes)", content.len());
    } else {
        println!("✓ 文件可读回（{} 字节）", content.len());
    }
    Ok(())
}

/// config convert：旧 EAPO 风格 txt → config.toml（迁移期工具）。
///
/// 支持 GraphicEQ / Preamp / Wide / AuralEnhancer / Reverb / Maximizer /
/// LoudnessCorrection；不支持的命令跳过并提示手动迁移。
pub fn config_convert(src: &str, out: Option<&str>, json: bool) -> Result<(), String> {
    let text = std::fs::read_to_string(src).map_err(|e| {
        if lang() == Lang::En {
            format!("Failed to read {src}: {e}")
        } else {
            format!("读取失败：{src}：{e}")
        }
    })?;
    let toml = convert_txt_to_toml(&text)?;
    let out_path = out
        .map(|s| s.to_string())
        .unwrap_or_else(|| Path::new(src).with_extension("toml").display().to_string());
    std::fs::write(&out_path, &toml).map_err(|e| {
        if lang() == Lang::En {
            format!("Failed to write {out_path}: {e}")
        } else {
            format!("写入失败：{out_path}：{e}")
        }
    })?;
    if json {
        println!(
            "{}",
            serde_json::json!({"source": src, "output": out_path, "toml": toml})
        );
    } else {
        if lang() == Lang::En {
            println!("✓ Converted {} -> {}", src, out_path);
        } else {
            println!("✓ 已转换 {} → {}", src, out_path);
        }
        println!("--- 输出预览 ---");
        println!("{toml}");
    }
    Ok(())
}

pub(super) fn convert_txt_to_toml(text: &str) -> Result<String, String> {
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Maximizer 段映射为当前模型名 `compressor`；无对应参数的旧字段（含 release）跳过写出。
    #[test]
    fn maximizer_converts_to_compressor_without_legacy_params() {
        let toml = convert_txt_to_toml(
            "Maximizer: GainBoostDb 6.0 MaxOutputDb -0.3 Release 10.0 Target 0.32 Lookahead 0.75\n",
        )
        .unwrap();
        assert!(
            toml.contains("type = \"compressor\""),
            "应生成当前模型名：{toml}"
        );
        assert!(!toml.contains("type = \"maximizer\""));
        assert!(
            !toml.contains("release_ms"),
            "release 固定自动，不应写出：{toml}"
        );
        for dropped in [
            "gain_boost_db",
            "max_output_db",
            "target =",
            "lookahead_ms",
            "release_ms",
        ] {
            assert!(!toml.contains(dropped), "{dropped} 应已丢弃：{toml}");
        }
    }

    /// Release-only 的 Maximizer：释放固定自动 → 不产生任何键，仅类型映射。
    #[test]
    fn maximizer_release_only() {
        let toml = convert_txt_to_toml("Maximizer: Release 20\n").unwrap();
        assert!(toml.contains("type = \"compressor\""));
        assert!(!toml.contains("release_ms"), "释放固定自动：{toml}");
    }

    #[test]
    fn wide_maps_intensity_to_supported_gain_key() {
        let toml = convert_txt_to_toml("Wide: Intensity 0.5\n").unwrap();
        assert!(toml.contains("type = \"wide\""), "{toml}");
        assert!(toml.contains("gain = 0.5"), "{toml}");
        assert!(!toml.contains("intensity"), "{toml}");
    }

    #[test]
    fn wide_rejects_non_finite_and_out_of_range_intensity() {
        let err = convert_txt_to_toml("Wide: Intensity NaN\n").unwrap_err();
        assert!(err.contains("第 1 行"), "{err}");
        let err = convert_txt_to_toml("Wide: Intensity 2.5\n").unwrap_err();
        assert!(err.contains("超出范围"), "{err}");
    }

    #[test]
    fn wide_maps_supported_air_side_itd_and_crossover() {
        let toml =
            convert_txt_to_toml("Wide: Gain 0.2 Air 0.3 SideITD 0.4 Crossover 300\n").unwrap();
        assert!(toml.contains("gain = 0.2"), "{toml}");
        assert!(toml.contains("air = 0.3"), "{toml}");
        assert!(toml.contains("side_itd = 0.4"), "{toml}");
        assert!(toml.contains("crossover_hz = 300"), "{toml}");
    }

    #[test]
    fn preamp_rejects_non_numeric_gain() {
        let err = convert_txt_to_toml("Preamp: abc\n").unwrap_err();
        assert!(err.contains("第 1 行"), "{err}");
        assert!(err.contains("不是数值"), "{err}");
    }

    #[test]
    fn graphic_eq_allows_single_band_and_rejects_empty_rest() {
        let toml = convert_txt_to_toml("GraphicEQ: 100 3.0\n").unwrap();
        assert!(toml.contains("type = \"peq\""), "{toml}");
        assert!(toml.contains("fc = 100"), "{toml}");
        assert!(convert_txt_to_toml("GraphicEQ: \n").is_ok());
    }

    #[test]
    fn graphic_eq_error_reports_line_number() {
        let err = convert_txt_to_toml("Preamp: 0\nGraphicEQ: 100 bad\n").unwrap_err();
        assert!(err.contains("第 2 行"), "{err}");
    }

    #[test]
    fn write_mapped_rejects_invalid_number_with_line() {
        let kv = parse_kv("Wet abc").unwrap();
        let mut out = String::new();
        let err = write_mapped(&mut out, &kv, 4, &[("wet", "wet")]).unwrap_err();
        assert!(err.contains("第 4 行"), "{err}");
    }
}

// ══════════════════════════════════════════════════════════════════════════════
// 快照 = 变更对比 + 基线保持
// ══════════════════════════════════════════════════════════════════════════════

#[cfg(test)]
mod parse_kv_tests {
    use super::*;

    /// `Key Value [unit]`：键转小写、单位（Hz/dB/ms）跳过。
    #[test]
    fn lowercases_keys_and_skips_units() {
        let kv = parse_kv("Gain 3.0 dB Freq 1000 Hz Q 0.7").unwrap();
        assert_eq!(kv.get("gain").map(String::as_str), Some("3.0"));
        assert_eq!(kv.get("freq").map(String::as_str), Some("1000"));
        assert_eq!(kv.get("q").map(String::as_str), Some("0.7"));
    }

    /// 奇数个 token：末尾落单的键忽略，不 panic。
    #[test]
    fn ignores_dangling_token() {
        let kv = parse_kv("Gain 3.0 Dangling").unwrap();
        assert_eq!(kv.len(), 1);
        assert_eq!(kv.get("gain").map(String::as_str), Some("3.0"));
    }
}
