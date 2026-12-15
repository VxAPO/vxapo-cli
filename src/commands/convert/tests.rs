//! commands/convert/tests.rs — txt → TOML 转换回归测试

use super::txt::{convert_txt_to_toml, parse_kv, write_mapped};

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
    let toml = convert_txt_to_toml("Wide: Gain 0.2 Air 0.3 SideITD 0.4 Crossover 300\n").unwrap();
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
