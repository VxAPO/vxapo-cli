//! knowledge/decode.rs — 属性友好名、DWORD 标签与槽位注记

use super::properties::{KNOWN_PREFIXES, KNOWN_PROPERTIES};

pub fn friendly_name(raw: &str) -> String {
    let lower = raw.to_lowercase();
    KNOWN_PROPERTIES
        .iter()
        .find(|(k, _)| k.to_lowercase() == lower)
        .map(|(_, m)| m.name.to_string())
        .unwrap_or_else(|| raw.to_string())
}

pub fn is_known_property(name: &str) -> bool {
    KNOWN_PREFIXES.iter().any(|prefix| name.starts_with(prefix))
}

pub fn decode_dword_label(name: &str, value: u32) -> String {
    if name == "{b3f8fa53-0004-438e-9003-51a46e139bfc},0" {
        return match value {
            1 => " (ACTIVE)".to_string(),
            2 => " (DISABLED)".to_string(),
            4 => " (NOTPRESENT)".to_string(),
            8 => " (UNPLUGGED)".to_string(),
            _ => format!(" (unknown=0x{value:02x})"),
        };
    }
    if name == "{b3f8fa53-0004-438e-9003-51a46e139bfc},9" {
        return if value == 0 {
            " (enhancements ENABLED)".to_string()
        } else {
            format!(" (flags=0x{value:02x})")
        };
    }
    if name == "{b3f8fa53-0004-438e-9003-51a46e139bfc},3" {
        return match value {
            1 => " (Speakers)".to_string(),
            2 => " (LineLevel)".to_string(),
            3 => " (Headphones)".to_string(),
            4 => " (Microphone)".to_string(),
            5 => " (Headset)".to_string(),
            6 => " (Handset)".to_string(),
            _ => String::new(),
        };
    }
    if name == "{1da5d803-d492-4edd-8c23-e0c0ffee7f0e},0" {
        return match value {
            1 => " (Speakers)".to_string(),
            3 => " (Headphones)".to_string(),
            4 => " (Microphone)".to_string(),
            5 => " (Headset)".to_string(),
            _ => String::new(),
        };
    }
    if name == "{1da5d803-d492-4edd-8c23-e0c0ffee7f0e},7" {
        return if value == 1 {
            " (Yes)".to_string()
        } else {
            String::new()
        };
    }
    if name == "{b3f8fa53-0004-438e-9003-51a46e139bfc},32" {
        return if value == 0 {
            " (default/not set)".to_string()
        } else {
            String::new()
        };
    }
    String::new()
}

pub fn apo_slot_annotation(name: &str) -> &'static str {
    if !name.starts_with("{d04e05a6") {
        return "";
    }
    if let Some(comma) = name.rfind(',')
        && let Ok(pid) = name[comma + 1..].parse::<u32>()
    {
        return match pid {
            0 => "  (FX metadata)",
            1 => "  (LFX slot)",
            2 => "  (GFX slot)",
            3 => "  (non-standard)",
            5 => "  (SFX slot)",
            6 => "  (MFX slot)",
            7 => "  (EFX slot)",
            _ => "  (unknown slot)",
        };
    }
    ""
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn friendly_name_maps_known_keys_case_insensitively() {
        assert_eq!(
            friendly_name("{A45C254E-DF1C-4EFD-8020-67D146A850E0},2"),
            "ConnectionName"
        );
        assert_eq!(friendly_name("{unknown}"), "{unknown}");
    }

    #[test]
    fn is_known_property_checks_prefix() {
        assert!(is_known_property(
            "{d04e05a6-594b-4fb6-a80d-01af5eed7d1d},5"
        ));
        assert!(!is_known_property("OtherValue"));
    }

    #[test]
    fn decode_dword_label_covers_device_state_and_flags() {
        let state = "{b3f8fa53-0004-438e-9003-51a46e139bfc},0";
        assert_eq!(decode_dword_label(state, 1), " (ACTIVE)");
        assert_eq!(decode_dword_label(state, 2), " (DISABLED)");
        assert_eq!(decode_dword_label(state, 4), " (NOTPRESENT)");
        assert_eq!(decode_dword_label(state, 8), " (UNPLUGGED)");
        assert!(decode_dword_label(state, 99).contains("unknown"));
        let flags = "{b3f8fa53-0004-438e-9003-51a46e139bfc},9";
        assert_eq!(decode_dword_label(flags, 0), " (enhancements ENABLED)");
        assert_eq!(decode_dword_label(flags, 1), " (flags=0x01)");
    }

    #[test]
    fn decode_dword_label_handles_form_factor_and_full_range() {
        let form = "{b3f8fa53-0004-438e-9003-51a46e139bfc},3";
        assert_eq!(decode_dword_label(form, 1), " (Speakers)");
        assert_eq!(decode_dword_label(form, 3), " (Headphones)");
        assert_eq!(decode_dword_label(form, 7), "");
        let mask = "{1da5d803-d492-4edd-8c23-e0c0ffee7f0e},0";
        assert_eq!(decode_dword_label(mask, 1), " (Speakers)");
        assert_eq!(decode_dword_label(mask, 5), " (Headset)");
        assert_eq!(decode_dword_label("{other},0", 1), "");
    }

    #[test]
    fn apo_slot_annotation_maps_slot_pids() {
        let prefix = "{d04e05a6-594b-4fb6-a80d-01af5eed7d1d}";
        assert_eq!(apo_slot_annotation(&format!("{prefix},5")), "  (SFX slot)");
        assert_eq!(apo_slot_annotation(&format!("{prefix},6")), "  (MFX slot)");
        assert_eq!(apo_slot_annotation(&format!("{prefix},7")), "  (EFX slot)");
        assert_eq!(apo_slot_annotation(&format!("{prefix},1")), "  (LFX slot)");
        assert_eq!(apo_slot_annotation(&format!("{prefix},2")), "  (GFX slot)");
        assert_eq!(
            apo_slot_annotation(&format!("{prefix},9")),
            "  (unknown slot)"
        );
        assert_eq!(apo_slot_annotation("{other},5"), "");
    }
}
