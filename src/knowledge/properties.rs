//! knowledge/properties.rs — MMDevices 属性键元数据与已知前缀

use std::collections::HashMap;
use std::sync::LazyLock;

pub struct PropertyMeta {
    pub name: &'static str,
}

pub static KNOWN_PROPERTIES: LazyLock<HashMap<&'static str, PropertyMeta>> = LazyLock::new(|| {
    let mut m = HashMap::new();
    m.insert(
        "{a45c254e-df1c-4efd-8020-67d146a850e0},2",
        PropertyMeta {
            name: "ConnectionName",
        },
    );
    m.insert(
        "{b3f8fa53-0004-438e-9003-51a46e139bfc},6",
        PropertyMeta { name: "DeviceName" },
    );
    m.insert(
        "{b3f8fa53-0004-438e-9003-51a46e139bfc},2",
        PropertyMeta { name: "DeviceDesc" },
    );
    m.insert(
        "{b3f8fa53-0004-438e-9003-51a46e139bfc},0",
        PropertyMeta {
            name: "DeviceState",
        },
    );
    m.insert(
        "{b3f8fa53-0004-438e-9003-51a46e139bfc},4",
        PropertyMeta {
            name: "CompositorID",
        },
    );
    m.insert(
        "{b3f8fa53-0004-438e-9003-51a46e139bfc},9",
        PropertyMeta {
            name: "AudioEndpoint_Flags",
        },
    );
    m.insert(
        "{b3f8fa53-0004-438e-9003-51a46e139bfc},3",
        PropertyMeta { name: "FormFactor" },
    );
    m.insert(
        "{1da5d803-d492-4edd-8c23-e0c0ffee7f0e},3",
        PropertyMeta {
            name: "ChannelMask",
        },
    );
    m.insert(
        "{1da5d803-d492-4edd-8c23-e0c0ffee7f0e},5",
        PropertyMeta {
            name: "DisableEnhancements",
        },
    );
    m.insert(
        "{f19f064d-082c-4e27-bc73-6882a1bb8e4c},0",
        PropertyMeta {
            name: "AudioFormat",
        },
    );
    m.insert(
        "{80f111c3-b103-42e1-afb6-db7a6fa8be1f},0",
        PropertyMeta { name: "DeviceHWId" },
    );
    m.insert(
        "{a45c254e-df1c-4efd-8020-67d146a850e0},24",
        PropertyMeta {
            name: "DeviceInterface",
        },
    );
    m.insert(
        "{9c119480-ddc2-4954-a150-5bd240d454ad},1",
        PropertyMeta {
            name: "DeviceInterfacePath",
        },
    );
    m.insert(
        "{9c119480-ddc2-4954-a150-5bd240d454ad},2",
        PropertyMeta {
            name: "DeviceInstanceId",
        },
    );
    m.insert(
        "{233164c8-1b2c-4c7d-bc68-b671687a2567},1",
        PropertyMeta {
            name: "DeviceInterface",
        },
    );
    m.insert(
        "{d04e05a6-594b-4fb6-a80d-01af5eed7d1d},1",
        PropertyMeta { name: "LFX_APO" },
    );
    m.insert(
        "{d04e05a6-594b-4fb6-a80d-01af5eed7d1d},2",
        PropertyMeta { name: "GFX_APO" },
    );
    m.insert(
        "{d04e05a6-594b-4fb6-a80d-01af5eed7d1d},5",
        PropertyMeta { name: "SFX_APO" },
    );
    m.insert(
        "{d04e05a6-594b-4fb6-a80d-01af5eed7d1d},6",
        PropertyMeta { name: "MFX_APO" },
    );
    m.insert(
        "{d04e05a6-594b-4fb6-a80d-01af5eed7d1d},7",
        PropertyMeta { name: "EFX_APO" },
    );
    m.insert(
        "{1da5d803-d492-4edd-8c23-e0c0ffee7f0e},2",
        PropertyMeta {
            name: "EndpointGUID",
        },
    );
    m.insert(
        "{1da5d803-d492-4edd-8c23-e0c0ffee7f0e},7",
        PropertyMeta {
            name: "FullRangeSpeakers",
        },
    );
    m.insert(
        "{1da5d803-d492-4edd-8c23-e0c0ffee7f0e},8",
        PropertyMeta {
            name: "DeviceClassGuid",
        },
    );
    m.insert(
        "{b3f8fa53-0004-438e-9003-51a46e139bfc},32",
        PropertyMeta {
            name: "EngineDeviceFormat",
        },
    );
    m
});

/// 已知属性前缀（`is_known_property` 判据）。
pub const KNOWN_PREFIXES: &[&str] = &[
    "{a45c254e",
    "{b3f8fa53",
    "{d04e05a6",
    "{80f111c3",
    "{9c119480",
    "{1da5d803",
    "{233164c8",
    "{f19f064d",
];
