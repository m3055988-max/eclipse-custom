//! Windows build gating: which features this Windows build supports.

use serde::Serialize;

/// Oldest build the app supports at all (Windows 11 22H2, ADR-0003).
pub const MIN_SUPPORTED_BUILD: u32 = 22621;

/// Newest build risky features were verified on. Newer builds still work,
/// but the UI warns that the feature has not been tested there yet.
pub const VERIFIED_BUILD: u32 = 26300;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Feature {
    /// Mica/Acrylic backdrops on windows via DWMWA_SYSTEMBACKDROP_TYPE.
    SystemBackdrop,
    /// The dock registered as an AppBar (reserves screen space).
    DockAppBar,
    /// Taskbar auto-hide through SHAppBarMessage.
    TaskbarAutoHide,
    /// Fully hidden taskbar (undocumented window handling).
    TaskbarFullHide,
    /// Discord Rich Presence over the local IPC pipe.
    DiscordPresence,
}

impl Feature {
    pub const ALL: [Feature; 5] = [
        Feature::SystemBackdrop,
        Feature::DockAppBar,
        Feature::TaskbarAutoHide,
        Feature::TaskbarFullHide,
        Feature::DiscordPresence,
    ];

    pub fn min_build(self) -> u32 {
        match self {
            // Documented: DWMWA_SYSTEMBACKDROP_TYPE needs 22621.
            Feature::SystemBackdrop => 22621,
            _ => MIN_SUPPORTED_BUILD,
        }
    }

    /// Relies on undocumented behaviour that Windows updates may change.
    pub fn undocumented(self) -> bool {
        matches!(self, Feature::TaskbarFullHide)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum Support {
    Supported,
    /// Works, but this build is newer than the one it was verified on.
    Unverified {
        verified: u32,
    },
    TooOld {
        required: u32,
    },
}

impl Support {
    pub fn usable(self) -> bool {
        !matches!(self, Support::TooOld { .. })
    }
}

pub fn support(feature: Feature, build: u32) -> Support {
    if build < feature.min_build() {
        Support::TooOld {
            required: feature.min_build(),
        }
    } else if feature.undocumented() && build > VERIFIED_BUILD {
        Support::Unverified {
            verified: VERIFIED_BUILD,
        }
    } else {
        Support::Supported
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_builds_are_rejected_with_the_required_build() {
        assert_eq!(
            support(Feature::SystemBackdrop, 22000),
            Support::TooOld { required: 22621 }
        );
        assert!(!support(Feature::DockAppBar, 19045).usable());
    }

    #[test]
    fn documented_features_work_on_newer_builds() {
        for f in [
            Feature::SystemBackdrop,
            Feature::DockAppBar,
            Feature::DiscordPresence,
        ] {
            assert_eq!(support(f, 30000), Support::Supported, "{f:?}");
        }
    }

    #[test]
    fn undocumented_features_warn_on_unverified_builds() {
        assert_eq!(
            support(Feature::TaskbarFullHide, VERIFIED_BUILD),
            Support::Supported
        );
        let s = support(Feature::TaskbarFullHide, VERIFIED_BUILD + 1);
        assert_eq!(
            s,
            Support::Unverified {
                verified: VERIFIED_BUILD
            }
        );
        assert!(s.usable());
    }

    #[test]
    fn serializes_for_the_ui() {
        let json = serde_json::to_string(&support(Feature::SystemBackdrop, 1)).unwrap();
        assert_eq!(json, r#"{"status":"tooOld","required":22621}"#);
    }
}
