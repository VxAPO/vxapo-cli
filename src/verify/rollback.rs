//! verify/rollback.rs — 安装前槽位备份与失败回滚（保留设备原有第三方 APO）

use vxapo_driver::{InstallMode, RegKey, RegValue, find_endpoint_path};
use windows::Win32::System::Registry::{HKEY, HKEY_LOCAL_MACHINE};

/// 5 个槽位值名（LFX/GFX/SFX/MFX/EFX），由三种安装模式的 premix/postmix 槽位并集得到。
pub(crate) fn slot_value_names() -> Vec<String> {
    let mut names = Vec::new();
    for m in [
        InstallMode::LfxGfx,
        InstallMode::SfxMfx,
        InstallMode::SfxEfx,
    ] {
        for slot in [m.premix_slot(), m.postmix_slot()] {
            let name = slot.value_name();
            if !names.contains(&name) {
                names.push(name);
            }
        }
    }
    names
}

/// 读取 FxProperties 下所有槽位的当前值（缺失的槽位不记录）。
pub(crate) fn capture_slots(root: HKEY, fx_path: &str) -> Vec<(String, RegValue)> {
    let Ok(key) = RegKey::open(root, fx_path) else {
        return Vec::new();
    };
    let mut saved = Vec::new();
    for name in slot_value_names() {
        if let Ok(value) = key.read_value(&name) {
            saved.push((name, value));
        }
    }
    saved
}

/// 安装前捕获端点 5 槽位原值（失败返回空，回滚时按无备份处理）。
pub(crate) fn capture_pre_install_slots(guid: &str) -> Vec<(String, RegValue)> {
    let Ok(endpoint) = find_endpoint_path(guid) else {
        return Vec::new();
    };
    capture_slots(HKEY_LOCAL_MACHINE, &format!("{endpoint}\\FxProperties"))
}

/// 当前槽位为空（值不存在或空串）时才写回原值，避免覆盖安装期间接管槽位的第三方 APO。
pub(crate) fn should_restore_slot(saved: &RegValue, current: Option<&RegValue>) -> bool {
    let current_empty = match current {
        None => true,
        Some(RegValue::Sz(s)) => s.trim().is_empty(),
        Some(_) => false,
    };
    if !current_empty {
        return false;
    }
    match saved {
        RegValue::Sz(s) => !s.trim().is_empty(),
        _ => true,
    }
}

/// 把捕获的槽位原值写回 FxProperties（按原值类型写）；返回无法恢复项的警告。
pub(crate) fn restore_slots(
    root: HKEY,
    fx_path: &str,
    saved: &[(String, RegValue)],
) -> Vec<String> {
    let mut warnings = Vec::new();
    if saved.is_empty() {
        return warnings;
    }
    let Ok(key) = RegKey::open_for_write(root, fx_path) else {
        warnings.push(format!("恢复槽位失败：无法以写权限打开 {fx_path}"));
        return warnings;
    };
    for (name, value) in saved {
        let current = key.read_value(name).ok();
        if !should_restore_slot(value, current.as_ref()) {
            continue;
        }
        let result = match value {
            RegValue::Sz(s) => key.write_sz(name, s),
            RegValue::Dword(d) => key.write_dword(name, *d),
            RegValue::Qword(q) => key.write_qword(name, *q),
            RegValue::Binary(b) => key.write_binary(name, b),
            RegValue::MultiSz(v) => key.write_multi_value(name, v),
        };
        if let Err(e) = result {
            warnings.push(format!("恢复槽位 {name} 失败：{e}"));
        }
    }
    warnings
}

/// 验证失败后的回滚：卸载 VxAPO，再恢复安装前槽位原值（第三方 APO 或原有 VxAPO 安装）。
pub(crate) fn rollback_install(guid: &str, saved: &[(String, RegValue)]) -> Vec<String> {
    let mut warnings = Vec::new();
    match vxapo_driver::uninstall_endpoint(guid) {
        Ok(()) => {
            if !saved.is_empty() {
                match find_endpoint_path(guid) {
                    Ok(endpoint) => warnings.extend(restore_slots(
                        HKEY_LOCAL_MACHINE,
                        &format!("{endpoint}\\FxProperties"),
                        saved,
                    )),
                    Err(e) => warnings.push(format!("回滚后定位端点失败：{e}")),
                }
            }
        }
        Err(e) => warnings.push(format!("回滚卸载失败：{e}")),
    }
    warnings
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Registry::HKEY_CURRENT_USER;

    #[test]
    fn slot_value_names_cover_all_five_slots() {
        let names = slot_value_names();
        assert_eq!(names.len(), 5, "{names:?}");
        assert!(names.iter().any(|n| n.ends_with(",0")), "LFX：{names:?}");
        assert!(names.iter().any(|n| n.ends_with(",3")), "GFX：{names:?}");
        assert!(names.iter().any(|n| n.ends_with(",5")), "SFX：{names:?}");
        assert!(names.iter().any(|n| n.ends_with(",6")), "MFX：{names:?}");
        assert!(names.iter().any(|n| n.ends_with(",7")), "EFX：{names:?}");
    }

    #[test]
    fn restore_only_when_slot_empty() {
        let saved = RegValue::Sz("{eacd2258-fcac-4ff4-b36d-419e924a6d79}".to_string());
        assert!(should_restore_slot(&saved, None));
        assert!(should_restore_slot(
            &saved,
            Some(&RegValue::Sz(String::new()))
        ));
        assert!(!should_restore_slot(
            &saved,
            Some(&RegValue::Sz(
                "{41c34613-0000-0000-0000-000000000000}".to_string()
            ))
        ));
        assert!(!should_restore_slot(&RegValue::Sz(String::new()), None));
    }

    #[test]
    fn capture_and_restore_roundtrip_preserves_value_type() {
        let rel = format!("Software\\VxAPO_CLI_Test_Rollback_{}", std::process::id());
        let fx = format!("{rel}\\FxProperties");
        let _ = RegKey::open(HKEY_CURRENT_USER, "Software").and_then(|k| k.delete_sub_key(&rel));
        let key = RegKey::create(HKEY_CURRENT_USER, &fx).unwrap();
        let eapo = "{eacd2258-fcac-4ff4-b36d-419e924a6d79}";
        key.write_sz("{d04e05a6-594b-4fb6-a80d-01af5eed7d1d},5", eapo)
            .unwrap();
        key.write_binary("{d04e05a6-594b-4fb6-a80d-01af5eed7d1d},7", &[1, 2, 3])
            .unwrap();
        drop(key);

        let saved = capture_slots(HKEY_CURRENT_USER, &fx);
        assert_eq!(saved.len(), 2, "{saved:?}");

        // 模拟 VxAPO 覆盖：清空槽位后再恢复。
        let key = RegKey::open_for_write(HKEY_CURRENT_USER, &fx).unwrap();
        key.delete_value("{d04e05a6-594b-4fb6-a80d-01af5eed7d1d},5")
            .unwrap();
        key.delete_value("{d04e05a6-594b-4fb6-a80d-01af5eed7d1d},7")
            .unwrap();
        drop(key);

        let warnings = restore_slots(HKEY_CURRENT_USER, &fx, &saved);
        assert!(warnings.is_empty(), "{warnings:?}");
        let key = RegKey::open(HKEY_CURRENT_USER, &fx).unwrap();
        assert_eq!(
            key.read_sz_value("{d04e05a6-594b-4fb6-a80d-01af5eed7d1d},5")
                .unwrap(),
            eapo
        );
        assert_eq!(
            key.read_binary_value("{d04e05a6-594b-4fb6-a80d-01af5eed7d1d},7")
                .unwrap(),
            vec![1, 2, 3]
        );
        drop(key);
        let _ = RegKey::open(HKEY_CURRENT_USER, "Software").and_then(|k| k.delete_sub_key(&rel));
    }
}
