use std::collections::HashSet;
use windows_registry::{Key, LOCAL_MACHINE, Type};

use super::endpoint::{Endpoint, EndpointKind};
use super::reg;
use crate::knowledge;

const PATH_RENDER: &str = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\MMDevices\\Audio\\Render";
const PATH_CAPTURE: &str =
    "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\MMDevices\\Audio\\Capture";

pub fn dump_endpoint(ep: &Endpoint) {
    let base = match ep.kind {
        EndpointKind::Playback => PATH_RENDER,
        EndpointKind::Capture => PATH_CAPTURE,
    };
    println!("\n  [{}] {}", ep.kind, ep.guid);

    // 打开设备子键
    let device_path = format!("{base}\\{}", ep.guid);
    if let Ok(device_key) = LOCAL_MACHINE.open(&device_path) {
        dump_key_inner(&device_key, "  ", false, &mut HashSet::new());
    }

    // Properties
    if let Ok(props) = LOCAL_MACHINE.open(format!("{device_path}\\Properties")) {
        println!("  ── Properties ──");
        let mut seen = HashSet::new();
        dump_key_inner(&props, "  ", true, &mut seen);
    }

    // FxProperties
    if let Ok(fx) = LOCAL_MACHINE.open(format!("{device_path}\\FxProperties")) {
        println!("  ── FxProperties ──");
        let mut seen = HashSet::new();
        dump_key_inner(&fx, "  ", true, &mut seen);
    }
}

fn dump_key_inner(key: &Key, indent: &str, filter: bool, seen: &mut HashSet<String>) {
    let Ok(values) = key.values() else {
        return;
    };
    for (name, val) in values {
        if filter && !knowledge::is_known_property(&name) {
            continue;
        }

        let display_name = knowledge::friendly_name(&name);

        if !seen.insert(name.clone()) {
            continue;
        }

        match val.ty() {
            Type::String | Type::ExpandString => {
                if let Some(s) = reg::parse_utf16_bytes(&val) {
                    let suffix = knowledge::apo_slot_annotation(&name);
                    println!("{indent}[SZ]  {display_name:<40} = {s}{suffix}");
                }
            }
            Type::U32 => {
                if val.len() >= 4 {
                    let d = u32::from_le_bytes([val[0], val[1], val[2], val[3]]);
                    let extra = knowledge::decode_dword_label(&name, d);
                    println!("{indent}[DW]  {display_name:<40} = 0x{d:08x}{extra}");
                }
            }
            Type::Bytes => {
                if name.starts_with("{d04e05a6") {
                    if let Some(s) = reg::parse_prop_string(&val) {
                        println!("{indent}[BIN] {display_name:<40} = {s}");
                    } else {
                        println!("{indent}[BIN] {display_name:<40} = {} bytes", val.len());
                    }
                } else if filter {
                    continue;
                } else {
                    let preview: Vec<String> =
                        val.iter().take(8).map(|b| format!("{b:02x}")).collect();
                    println!(
                        "{indent}[BIN] {display_name:<40} = [{}...] ({} bytes)",
                        preview.join(" "),
                        val.len()
                    );
                }
            }
            Type::MultiString => {
                if let Some(s) = reg::parse_multi_utf16(&val) {
                    println!("{indent}[MSZ] {display_name:<40} = {s}");
                }
            }
            Type::U64 => {
                if val.len() >= 8 {
                    let q = u64::from_le_bytes([
                        val[0], val[1], val[2], val[3], val[4], val[5], val[6], val[7],
                    ]);
                    println!("{indent}[QW]  {display_name:<40} = 0x{q:016x} ({q})");
                }
            }
            other => {
                if !filter {
                    println!(
                        "{indent}[??]  {display_name:<40} = ({other:?}, {} bytes)",
                        val.len()
                    );
                }
            }
        }
    }
}
