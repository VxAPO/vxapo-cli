//! verify/trigger.rs — 触发端点 APO 建图（IMMDevice → IAudioClient → Initialize）

use std::time::Duration;

use windows::core::HSTRING;

use crate::i18n::tr;

/// 触发指定端点 APO 建图：IMMDevice → IAudioClient → GetMixFormat → Initialize。
/// 仅 Initialize、不启动/停止流（对齐 EAPO testAPOInstallation，避免干扰设备状态）。
/// 瞬时错误重试 5×500ms。
pub(crate) fn trigger_apo_load(guid: &str, is_capture: bool) -> Result<(), String> {
    use windows::Win32::Media::Audio::{
        AUDCLNT_E_DEVICE_INVALIDATED, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_NOPERSIST,
        IAudioClient, IMMDeviceEnumerator, MMDeviceEnumerator,
    };
    use windows::Win32::System::Com::{
        CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    };

    let flow = if is_capture {
        "0.0.1.00000000"
    } else {
        "0.0.0.00000000"
    };
    let id = format!("{{{flow}}}.{guid}");
    let mut last_err = tr("触发 APO 加载失败", "APO load trigger failed").to_string();

    for _ in 0..5 {
        // SAFETY: COM 初始化无前置条件；S_OK/S_FALSE 均合法。
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let result = (|| -> windows::core::Result<()> {
            // SAFETY: MMDeviceEnumerator 为有效 COM 类；GetDevice 需要合法端点 id。
            let enumerator: IMMDeviceEnumerator =
                unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }?;
            let device = unsafe { enumerator.GetDevice(&HSTRING::from(&id)) }?;
            let client: IAudioClient = unsafe { device.Activate(CLSCTX_ALL, None) }?;
            let format = unsafe { client.GetMixFormat() }?;
            let hr = unsafe {
                client.Initialize(
                    AUDCLNT_SHAREMODE_SHARED,
                    AUDCLNT_STREAMFLAGS_NOPERSIST,
                    1_000_000,
                    0,
                    format,
                    None,
                )
            };
            // SAFETY: format 由 GetMixFormat 分配，须 CoTaskMemFree。
            unsafe {
                CoTaskMemFree(Some(format as *const _));
            }
            hr?;
            Ok(())
        })();

        match result {
            Ok(()) => return Ok(()),
            Err(e) => {
                let code = e.code().0 as u32;
                last_err = format!("{e}");
                let transient =
                    code == AUDCLNT_E_DEVICE_INVALIDATED.0 as u32 || code == 0x8000_000A;
                if !transient {
                    break;
                }
                std::thread::sleep(Duration::from_millis(500));
            }
        }
    }
    Err(last_err)
}
