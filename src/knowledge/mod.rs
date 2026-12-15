//! knowledge/mod.rs — 注册表属性/CLSID 知识表与标签解码（重导出）

mod clsid;
mod decode;
mod properties;

pub use clsid::{
    EAPO_POST_MIX_CLSID, EAPO_PRE_MIX_CLSID, KNOWN_APO_CLSIDS_NORMALIZED, SYSTEM_APO_CLSIDS,
    is_system_apo, normalize_clsid,
};
pub use decode::{apo_slot_annotation, decode_dword_label, friendly_name, is_known_property};
