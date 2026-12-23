pub mod fs;
pub mod icon;
pub mod media;
pub mod ocr;
pub mod ort_util;
pub mod siglip;
pub mod vision;

use crate::ffi::swift_bridge::BridgeCapabilities;

pub fn get_bridge_capabilities() -> BridgeCapabilities {
    BridgeCapabilities {
        bridge_version: "windows-ort-1.0.0".into(),
        os_version: "Windows".into(),
        supports_aesthetics_v15: true,
        supports_foundation_models: false,
        photo_kit_auth_status: -1,
    }
}
