//! commands/status/volume.rs — 端点主音量表（COM 一次建表）

use crate::knowledge::normalize_clsid;

/// 查询全部活动端点的主音量（端点 GUID 大写无花括号 → 0.0–1.0）。
///
/// **为什么自起 COM 枚举而不走 driver**：driver facade 只暴露设备/槽位/安装状态，
/// 没有端点音量查询接口；这里按端点 GUID 直接问 `IAudioEndpointVolume`，
/// 仅供 `list --json` 的展示字段，不参与安装/卸载写路径。
///
/// **一次建表**：COM 初始化一次、每流枚举一次、每端点 Activate 一次，
/// 省去 N 台设备 = N 次 COM 初始化 + N×M 次 GetId 字符串转换（`list --json`
/// 的耗时大头）。首个命中的流优先（Render 先于 Capture）。
pub(super) fn endpoint_volume_map() -> std::collections::HashMap<String, f32> {
    use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
    use windows::Win32::Media::Audio::{
        DEVICE_STATE_ACTIVE, EDataFlow, IMMDeviceEnumerator, MMDeviceEnumerator,
    };
    use windows::Win32::System::Com::{
        CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
    };

    let mut map = std::collections::HashMap::new();
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let enumerator: IMMDeviceEnumerator =
            match CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) {
                Ok(e) => e,
                Err(_) => return map,
            };
        for flow in [EDataFlow(0), EDataFlow(1)] {
            let Ok(collection) = enumerator.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE) else {
                continue;
            };
            let Ok(count) = collection.GetCount() else {
                continue;
            };
            for i in 0..count {
                let Ok(device) = collection.Item(i) else {
                    continue;
                };
                let Ok(id) = device.GetId() else {
                    continue;
                };
                // 端点 ID 形如 `{0.0.0.00000000}.{endpoint-guid}`；末段即端点 GUID。
                let id_str = id.to_string().unwrap_or_default();
                let Some(guid_part) = id_str.rsplit('.').next() else {
                    continue;
                };
                let key = normalize_clsid(guid_part).to_ascii_uppercase();
                if map.contains_key(&key) {
                    continue; // 首个命中的流优先。
                }
                let volume: Option<IAudioEndpointVolume> =
                    device.Activate(CLSCTX_ALL, Some(std::ptr::null())).ok();
                if let Some(vol) = volume.and_then(|v| v.GetMasterVolumeLevelScalar().ok()) {
                    map.insert(key, vol);
                }
            }
        }
    }
    map
}
