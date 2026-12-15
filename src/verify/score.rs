//! verify/score.rs — 模式名/尝试顺序/管道上报计分（纯逻辑）

use vxapo_driver::InstallMode;

/// 模式尝试顺序：preferred 第一，其余按 EAPO 回退序 [SfxEfx, SfxMfx, LfxGfx]。
pub(crate) fn mode_order(preferred: InstallMode) -> Vec<InstallMode> {
    let mut v = vec![preferred];
    for m in [
        InstallMode::SfxEfx,
        InstallMode::SfxMfx,
        InstallMode::LfxGfx,
    ] {
        if m != preferred {
            v.push(m);
        }
    }
    v
}

/// 管道上报集合。
#[derive(Default)]
pub(crate) struct PipeReport {
    pub(crate) premix_init: bool,
    pub(crate) postmix_init: bool,
    pub(crate) child_premix: bool,
    pub(crate) child_postmix: bool,
    pub(crate) messages: u32,
}

/// 解析一条管道消息；`device_guid` 非空时只接受该端点的消息（大小写不敏感）。
pub(crate) fn parse_pipe_message(line: &str, device_guid: Option<&str>, report: &mut PipeReport) {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else {
        return;
    };
    if let Some(expected) = device_guid {
        let got = v.get("deviceGuid").and_then(|s| s.as_str()).unwrap_or("");
        if !got.eq_ignore_ascii_case(expected) {
            return;
        }
    }
    report.messages += 1;
    let stage = v.get("stage").and_then(|s| s.as_str()).unwrap_or("");
    let phase = v.get("phase").and_then(|s| s.as_str()).unwrap_or("");
    match (stage, phase) {
        ("premix", "initialize") => report.premix_init = true,
        ("postmix", "initialize") => report.postmix_init = true,
        ("premix", "child_apo") => report.child_premix = true,
        ("postmix", "child_apo") => report.child_postmix = true,
        _ => {}
    }
}

/// 计分：premix init 20 + child_premix 2 + postmix init 10 + child_postmix 1。
/// 满分按设备类型：render=33、capture=22（capture 不装 PostMix）。
/// 子 APO 判据：期望存在（注册表有 PreMixChild/PostMixChild）且收到 child_apo，
/// 或期望为空视为通过。
pub(crate) fn score_of(
    report: &PipeReport,
    is_capture: bool,
    expected_premix: bool,
    expected_postmix: bool,
) -> u32 {
    let mut s = 0u32;
    if report.premix_init {
        s += 20;
    }
    if !expected_premix || report.child_premix {
        s += 2;
    }
    if !is_capture {
        if report.postmix_init {
            s += 10;
        }
        if !expected_postmix || report.child_postmix {
            s += 1;
        }
    }
    s
}

/// 收集是否已收齐全部预期阶段（提前结束条件）。
pub(crate) fn report_complete(
    report: &PipeReport,
    is_capture: bool,
    expected_premix: bool,
    expected_postmix: bool,
) -> bool {
    let pre_done = report.premix_init && (!expected_premix || report.child_premix);
    if is_capture {
        return pre_done;
    }
    pre_done && report.postmix_init && (!expected_postmix || report.child_postmix)
}

#[cfg(test)]
mod tests {
    use super::*;

    const GUID: &str = "{41c34613-6e8d-4a8f-9d1c-2b3e4f5a6b7c}";

    #[test]
    fn mode_order_preferred_first_with_eapo_fallback() {
        assert_eq!(
            mode_order(InstallMode::SfxMfx),
            vec![
                InstallMode::SfxMfx,
                InstallMode::SfxEfx,
                InstallMode::LfxGfx
            ]
        );
        assert_eq!(
            mode_order(InstallMode::LfxGfx),
            vec![
                InstallMode::LfxGfx,
                InstallMode::SfxEfx,
                InstallMode::SfxMfx
            ]
        );
        assert_eq!(
            mode_order(InstallMode::SfxEfx),
            vec![
                InstallMode::SfxEfx,
                InstallMode::SfxMfx,
                InstallMode::LfxGfx
            ]
        );
    }

    #[test]
    fn render_full_score_is_33() {
        let report = PipeReport {
            premix_init: true,
            postmix_init: true,
            child_premix: true,
            child_postmix: true,
            messages: 4,
        };
        assert_eq!(score_of(&report, false, true, true), 33);
    }

    #[test]
    fn capture_full_score_is_22_and_postmix_ignored() {
        let report = PipeReport {
            premix_init: true,
            postmix_init: true,
            child_premix: true,
            child_postmix: true,
            messages: 4,
        };
        assert_eq!(score_of(&report, true, true, true), 22);
    }

    #[test]
    fn clean_install_without_original_apo_scores_full() {
        // 无原始 APO → 期望为空 → child 视为通过，干净安装也拿满分。
        let report = PipeReport {
            premix_init: true,
            postmix_init: true,
            child_premix: false,
            child_postmix: false,
            messages: 2,
        };
        assert_eq!(score_of(&report, false, false, false), 33);
    }

    #[test]
    fn missing_expected_child_scores_lower() {
        let report = PipeReport {
            premix_init: true,
            postmix_init: true,
            child_premix: false,
            child_postmix: true,
            messages: 3,
        };
        // 期望 PreMix 子 APO 但未创建 → 缺 +2。
        assert_eq!(score_of(&report, false, true, true), 31);
    }

    #[test]
    fn parse_pipe_message_sets_flags() {
        let mut r = PipeReport::default();
        parse_pipe_message(
            r#"{"deviceGuid":"{x}","stage":"premix","phase":"initialize"}"#,
            None,
            &mut r,
        );
        parse_pipe_message(
            r#"{"deviceGuid":"{x}","stage":"postmix","phase":"child_apo"}"#,
            None,
            &mut r,
        );
        assert!(r.premix_init);
        assert!(r.child_postmix);
        assert!(!r.postmix_init);
        assert!(!r.child_premix);
    }

    #[test]
    fn parse_pipe_message_filters_other_device_guid() {
        let mut r = PipeReport::default();
        parse_pipe_message(
            &format!(r#"{{"deviceGuid":"{GUID}","stage":"premix","phase":"initialize"}}"#),
            Some(&GUID.to_uppercase()),
            &mut r,
        );
        assert!(r.premix_init);
        assert_eq!(r.messages, 1);
        parse_pipe_message(
            r#"{"deviceGuid":"{00000000-0000-0000-0000-000000000000}","stage":"postmix","phase":"initialize"}"#,
            Some(GUID),
            &mut r,
        );
        assert!(!r.postmix_init);
        assert_eq!(r.messages, 1);
    }

    #[test]
    fn report_complete_detects_expected_stages() {
        let mut report = PipeReport::default();
        assert!(!report_complete(&report, false, true, true));
        report.premix_init = true;
        report.postmix_init = true;
        assert!(!report_complete(&report, false, true, true));
        report.child_premix = true;
        report.child_postmix = true;
        assert!(report_complete(&report, false, true, true));
        assert!(report_complete(&report, true, true, true));
        let clean = PipeReport {
            premix_init: true,
            postmix_init: true,
            ..Default::default()
        };
        assert!(report_complete(&clean, false, false, false));
    }
}
