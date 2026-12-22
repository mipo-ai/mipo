//! Read-only detection of OS-level full-disk encryption posture.
//!
//! MIPO never modifies system disk-encryption settings without explicit user
//! action outside the application. When disk encryption is off (or cannot be
//! confirmed), this module returns a structured advisory for the UI and audit
//! status endpoints.

#![allow(dead_code)]
use serde_json::{Value, json};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiskEncryptionStatus {
    pub platform: &'static str,
    /// `"enabled" | "disabled" | "unknown"`
    pub status: &'static str,
    pub encrypted: Option<bool>,
    pub detail: String,
    pub advisory: Option<String>,
}

impl DiskEncryptionStatus {
    pub fn to_json(&self) -> Value {
        json!({
            "platform": self.platform,
            "status": self.status,
            "encrypted": self.encrypted,
            "detail": self.detail,
            "advisory": self.advisory,
        })
    }
}

/// Inspect the host operating system's disk encryption status (read-only).
pub fn detect() -> DiskEncryptionStatus {
    #[cfg(target_os = "macos")]
    {
        detect_macos()
    }
    #[cfg(target_os = "windows")]
    {
        detect_windows()
    }
    #[cfg(target_os = "linux")]
    {
        detect_linux()
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        DiskEncryptionStatus {
            platform: std::env::consts::OS,
            status: "unknown",
            encrypted: None,
            detail: "Disk encryption check is not implemented for this platform".to_owned(),
            advisory: Some("Verify full-disk encryption is enabled in your OS settings.".to_owned()),
        }
    }
}

#[cfg(target_os = "macos")]
fn detect_macos() -> DiskEncryptionStatus {
    let output = std::process::Command::new("/usr/bin/fdesetup")
        .arg("status")
        .output();
    match output {
        Ok(out) => {
            let text = String::from_utf8_lossy(&out.stdout).trim().to_owned();
            let err = String::from_utf8_lossy(&out.stderr).trim().to_owned();
            parse_macos_fdesetup(if text.is_empty() { &err } else { &text })
        }
        Err(error) => DiskEncryptionStatus {
            platform: "macos",
            status: "unknown",
            encrypted: None,
            detail: format!("Unable to query FileVault status: {error}"),
            advisory: Some("Confirm FileVault is enabled in System Settings -> Privacy & Security.".to_owned()),
        },
    }
}

pub fn parse_macos_fdesetup(output: &str) -> DiskEncryptionStatus {
    let lower = output.to_ascii_lowercase();
    if lower.contains("filevault is on") {
        DiskEncryptionStatus {
            platform: "macos",
            status: "enabled",
            encrypted: Some(true),
            detail: "macOS FileVault is enabled".to_owned(),
            advisory: None,
        }
    } else if lower.contains("filevault is off") {
        DiskEncryptionStatus {
            platform: "macos",
            status: "disabled",
            encrypted: Some(false),
            detail: "macOS FileVault is off".to_owned(),
            advisory: Some(
                "System disk encryption (FileVault) is currently off. Enable FileVault in System Settings -> Privacy & Security to strengthen protection if this computer is lost or stolen."
                    .to_owned(),
            ),
        }
    } else {
        DiskEncryptionStatus {
            platform: "macos",
            status: "unknown",
            encrypted: None,
            detail: if output.trim().is_empty() {
                "FileVault status unavailable".to_owned()
            } else {
                output.trim().chars().take(160).collect()
            },
            advisory: Some("Confirm FileVault is enabled in System Settings -> Privacy & Security.".to_owned()),
        }
    }
}

#[cfg(target_os = "windows")]
fn detect_windows() -> DiskEncryptionStatus {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let output = std::process::Command::new("manage-bde")
        .args(["-status", "C:"])
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    match output {
        Ok(out) => {
            let text = String::from_utf8_lossy(&out.stdout).to_owned();
            parse_windows_bitlocker(&text)
        }
        Err(error) => DiskEncryptionStatus {
            platform: "windows",
            status: "unknown",
            encrypted: None,
            detail: format!("Unable to query BitLocker status: {error}"),
            advisory: Some("Confirm Windows Device Encryption / BitLocker is enabled in Windows Settings.".to_owned()),
        },
    }
}

pub fn parse_windows_bitlocker(output: &str) -> DiskEncryptionStatus {
    let lower = output.to_ascii_lowercase();
    if lower.contains("protection on") || lower.contains("fully encrypted") || lower.contains("percentage encrypted: 100") {
        DiskEncryptionStatus {
            platform: "windows",
            status: "enabled",
            encrypted: Some(true),
            detail: "Windows BitLocker protection is enabled on C:".to_owned(),
            advisory: None,
        }
    } else if lower.contains("protection off") || lower.contains("fully decrypted") || lower.contains("percentage encrypted: 0") {
        DiskEncryptionStatus {
            platform: "windows",
            status: "disabled",
            encrypted: Some(false),
            detail: "Windows BitLocker protection is off on C:".to_owned(),
            advisory: Some(
                "System disk encryption (BitLocker / Device Encryption) appears disabled. Enable it in Windows Settings -> Privacy & Security -> Device Encryption."
                    .to_owned(),
            ),
        }
    } else {
        DiskEncryptionStatus {
            platform: "windows",
            status: "unknown",
            encrypted: None,
            detail: "BitLocker status could not be determined without elevated privileges".to_owned(),
            advisory: Some("Confirm Windows Device Encryption / BitLocker is enabled in Windows Settings.".to_owned()),
        }
    }
}

#[cfg(target_os = "linux")]
fn detect_linux() -> DiskEncryptionStatus {
    match std::fs::read_to_string("/proc/mounts") {
        Ok(mounts) => parse_linux_mounts(&mounts),
        Err(error) => DiskEncryptionStatus {
            platform: "linux",
            status: "unknown",
            encrypted: None,
            detail: format!("Unable to inspect /proc/mounts: {error}"),
            advisory: Some("Confirm LUKS / dm-crypt disk encryption is active for your home volume.".to_owned()),
        },
    }
}

pub fn parse_linux_mounts(mounts: &str) -> DiskEncryptionStatus {
    let has_crypt = mounts.lines().any(|line| {
        let mut parts = line.split_whitespace();
        let dev = parts.next().unwrap_or("");
        let target = parts.next().unwrap_or("");
        (target == "/" || target == "/home")
            && (dev.contains("/dev/mapper/") || dev.contains("crypt") || dev.contains("luks"))
    });
    if has_crypt {
        DiskEncryptionStatus {
            platform: "linux",
            status: "enabled",
            encrypted: Some(true),
            detail: "Encrypted root/home device mapper volume detected".to_owned(),
            advisory: None,
        }
    } else {
        DiskEncryptionStatus {
            platform: "linux",
            status: "unknown",
            encrypted: None,
            detail: "No dm-crypt/LUKS mount detected for / or /home".to_owned(),
            advisory: Some("Confirm LUKS / dm-crypt full-disk encryption is enabled for sensitive local data.".to_owned()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_macos_filevault_states() {
        let on = parse_macos_fdesetup("FileVault is On.\n");
        assert_eq!(on.status, "enabled");
        assert_eq!(on.encrypted, Some(true));
        assert!(on.advisory.is_none());

        let off = parse_macos_fdesetup("FileVault is Off.\n");
        assert_eq!(off.status, "disabled");
        assert_eq!(off.encrypted, Some(false));
        assert!(off.advisory.is_some());
    }

    #[test]
    fn parses_windows_bitlocker_states() {
        let on = parse_windows_bitlocker("Conversion Status: Fully Encrypted\nProtection Status: Protection On\n");
        assert_eq!(on.status, "enabled");
        assert_eq!(on.encrypted, Some(true));

        let off = parse_windows_bitlocker("Conversion Status: Fully Decrypted\nProtection Status: Protection Off\n");
        assert_eq!(off.status, "disabled");
        assert_eq!(off.encrypted, Some(false));
    }

    #[test]
    fn parses_linux_mounts_for_dm_crypt() {
        let on = parse_linux_mounts("/dev/mapper/nvme0n1p3_crypt / ext4 rw 0 0\n");
        assert_eq!(on.status, "enabled");
        assert_eq!(on.encrypted, Some(true));

        let plain = parse_linux_mounts("/dev/sda1 / ext4 rw 0 0\n");
        assert_eq!(plain.status, "unknown");
        assert!(plain.advisory.is_some());
    }
}
