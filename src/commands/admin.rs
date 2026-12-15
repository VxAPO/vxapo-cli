//! commands/admin.rs — 管理员权限探测

use std::sync::LazyLock;

use crate::i18n::{Lang, lang};

/// 管理员写探测父键（与 driver 全局软件键同源；子键 `CLIProbe` 在探测后删除）。
pub(crate) const ADMIN_PROBE_PARENT: &str = vxapo_driver::VXAPO_REG_ROOT;

/// 管理员写探测键：`{VXAPO_REG_ROOT}\CLIProbe`。
pub(crate) static ADMIN_PROBE_KEY: LazyLock<String> =
    LazyLock::new(|| format!(r"{}\CLIProbe", vxapo_driver::VXAPO_REG_ROOT));

/// 管理员检查（install/uninstall 需 HKLM 写权限）。
///
/// 真实写验证：create 探测键后写入一个值再删除。仅 create/open 成功不足以证明写权限
/// （键已存在时无写权限的用户也可能打开成功，导致 install 阶段才报 0x80070005）。
pub fn require_admin() -> Result<(), String> {
    let root = windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;
    let probe_ok = match vxapo_driver::RegKey::create(root, ADMIN_PROBE_KEY.as_str()) {
        Ok(key) => {
            // 写入探测值：有 HKLM 写权限才成功。
            let ok = key.write_sz("CLIProbe", "1").is_ok();
            let _ = key.delete_value("CLIProbe");
            drop(key);
            // delete_sub_key 是相对句柄语义：打开父键后传相对子键名。
            let _ = vxapo_driver::RegKey::open(root, ADMIN_PROBE_PARENT)
                .and_then(|k| k.delete_sub_key("CLIProbe"));
            ok
        }
        Err(_) => false,
    };
    if probe_ok {
        Ok(())
    } else if lang() == Lang::En {
        Err(
            "Administrator privileges required (write to HKLM). Please run CLI as Administrator."
                .to_string(),
        )
    } else {
        Err(
            "需要管理员权限（写入 HKLM）。请以管理员身份运行 CLI（右键→以管理员身份运行）。"
                .to_string(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn admin_probe_key_is_child_of_parent() {
        assert!(ADMIN_PROBE_KEY.starts_with(ADMIN_PROBE_PARENT));
        assert!(ADMIN_PROBE_KEY.ends_with(r"\CLIProbe"));
        assert_eq!(ADMIN_PROBE_PARENT, vxapo_driver::VXAPO_REG_ROOT);
        assert_eq!(ADMIN_PROBE_KEY.as_str(), r"SOFTWARE\VxAPO\CLIProbe");
    }
}
