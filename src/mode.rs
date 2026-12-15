//! mode.rs — 安装模式 canonical 字符串（CLI JSON 契约统一出口）

use vxapo_driver::InstallMode;

/// 安装模式 canonical 字符串：`LfxGfx` / `SfxMfx` / `SfxEfx`。
/// `list --json` 的 `install_mode`、`CliOk.mode`、进度事件 `mode`、stale `inferred_mode`
/// 共用此转换，与 driver 侧写法一致。
pub(crate) fn mode_str(m: InstallMode) -> &'static str {
    match m {
        InstallMode::LfxGfx => "LfxGfx",
        InstallMode::SfxMfx => "SfxMfx",
        InstallMode::SfxEfx => "SfxEfx",
    }
}

/// driver 侧模式名归一化到 canonical 字符串（未知值原样返回）。
pub(crate) fn canonical_mode(raw: &str) -> String {
    match raw.to_ascii_lowercase().as_str() {
        "lfxgfx" | "lfx_gfx" => "LfxGfx".to_string(),
        "sfxmfx" | "sfx_mfx" => "SfxMfx".to_string(),
        "sfxefx" | "sfx_efx" => "SfxEfx".to_string(),
        _ => raw.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_str_matches_event_contract() {
        assert_eq!(mode_str(InstallMode::LfxGfx), "LfxGfx");
        assert_eq!(mode_str(InstallMode::SfxMfx), "SfxMfx");
        assert_eq!(mode_str(InstallMode::SfxEfx), "SfxEfx");
    }

    #[test]
    fn canonical_mode_normalizes_variants() {
        assert_eq!(canonical_mode("SfxEfx"), "SfxEfx");
        assert_eq!(canonical_mode("SFX_EFX"), "SfxEfx");
        assert_eq!(canonical_mode("sfxmfx"), "SfxMfx");
        assert_eq!(canonical_mode("LfxGfx"), "LfxGfx");
        assert_eq!(canonical_mode(""), "");
        assert_eq!(canonical_mode("other"), "other");
    }
}
