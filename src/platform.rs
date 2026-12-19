//! Operating system and environment detection.
//!
//! Termux and WSL are not separate Rust targets: Termux binaries are built
//! for `target_os = "android"` and WSL ones for `target_os = "linux"`, so
//! both are recognised at run time from the environment and the kernel.
//! Nothing here starts a subprocess.

use crate::terminal::EnvFn;
use std::path::PathBuf;

fn non_empty(env: EnvFn, key: &str) -> Option<String> {
    env(key).filter(|v| !v.trim().is_empty())
}

/// Termux exports `TERMUX_VERSION` (app 0.118+) and points `PREFIX` into
/// its private data directory; either one is enough.
pub fn is_termux(env: EnvFn) -> bool {
    non_empty(env, "TERMUX_VERSION").is_some()
        || non_empty(env, "TERMUX_APP__PACKAGE_NAME").is_some()
        || env("PREFIX").is_some_and(|p| p.contains("/com.termux/"))
}

/// Termux's `usr` directory (`$PREFIX`), when running inside Termux.
pub fn termux_prefix(env: EnvFn) -> Option<PathBuf> {
    if !is_termux(env) {
        return None;
    }
    Some(
        non_empty(env, "PREFIX")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/data/data/com.termux/files/usr")),
    )
}

/// "Termux 0.118.1", or just "Termux" when the version is not exported.
pub fn termux_name(env: EnvFn) -> String {
    match non_empty(env, "TERMUX_VERSION") {
        Some(v) => format!("Termux {}", v.trim()),
        None => "Termux".to_string(),
    }
}

/// Windows Subsystem for Linux.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wsl {
    /// 1 or 2, when the kernel tells.
    pub version: Option<u8>,
}

impl Wsl {
    pub fn label(self) -> String {
        match self.version {
            Some(v) => format!("WSL{}", v),
            None => "WSL".to_string(),
        }
    }
}

/// WSL from the kernel release ("…-microsoft-standard-WSL2" on WSL2,
/// "…-Microsoft" on WSL1), or from the variables WSL exports.
pub fn wsl(env: EnvFn, kernel_release: Option<&str>) -> Option<Wsl> {
    let rel = kernel_release.unwrap_or_default().to_ascii_lowercase();
    if rel.contains("wsl2") || rel.contains("microsoft-standard") {
        return Some(Wsl { version: Some(2) });
    }
    if rel.contains("microsoft") {
        return Some(Wsl { version: Some(1) });
    }
    if non_empty(env, "WSL_DISTRO_NAME").is_some() || non_empty(env, "WSL_INTEROP").is_some() {
        return Some(Wsl { version: None });
    }
    None
}

/// The running kernel's release string (Linux only; no subprocess).
pub fn kernel_release() -> Option<String> {
    if cfg!(target_os = "linux") {
        std::fs::read_to_string("/proc/sys/kernel/osrelease")
            .ok()
            .map(|s| s.trim().to_string())
    } else {
        None
    }
}

pub fn detect_wsl() -> Option<Wsl> {
    let env = |k: &str| std::env::var(k).ok();
    wsl(&env, kernel_release().as_deref())
}

// ---------------------------------------------------------------- Android

/// An Android system property (`getprop`), read through bionic directly.
#[cfg(target_os = "android")]
pub fn android_prop(name: &str) -> Option<String> {
    let key = std::ffi::CString::new(name).ok()?;
    // PROP_VALUE_MAX is 92 bytes, terminating NUL included.
    let mut buf = [0 as libc::c_char; 92];
    // SAFETY: `key` is NUL-terminated and `buf` has PROP_VALUE_MAX bytes,
    // the most __system_property_get ever writes.
    let len = unsafe { libc::__system_property_get(key.as_ptr(), buf.as_mut_ptr()) };
    if len <= 0 {
        return None;
    }
    // SAFETY: bionic always NUL-terminates the value it wrote.
    let value = unsafe { std::ffi::CStr::from_ptr(buf.as_ptr()) };
    Some(value.to_string_lossy().trim().to_string()).filter(|v| !v.is_empty())
}

#[cfg(not(target_os = "android"))]
pub fn android_prop(_name: &str) -> Option<String> {
    None
}

pub type PropFn<'a> = &'a dyn Fn(&str) -> Option<String>;

/// "Android 14", or "Android" when the release is not readable.
pub fn android_version(prop: PropFn) -> String {
    match prop("ro.build.version.release") {
        Some(v) => format!("Android {}", v),
        None => "Android".to_string(),
    }
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(first) => first.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

/// "Google Pixel 7", "Samsung SM-S911B": the manufacturer is added unless
/// the model already starts with it.
pub fn android_device(prop: PropFn) -> Option<String> {
    let model = prop("ro.product.marketname").or_else(|| prop("ro.product.model"))?;
    let maker = prop("ro.product.manufacturer")
        .or_else(|| prop("ro.product.brand"))
        .map(|m| capitalize(&m));
    Some(match maker {
        Some(m) if !model.to_lowercase().starts_with(&m.to_lowercase()) => {
            format!("{} {}", m, model)
        }
        _ => model,
    })
}

/// The system-on-chip: "Qualcomm SM8450", "Google Tensor G2"…, from the
/// Android 12+ properties, then the older board/platform names.
pub fn android_soc(prop: PropFn) -> Option<String> {
    if let Some(model) = prop("ro.soc.model") {
        let maker = prop("ro.soc.manufacturer").map(|m| match m.as_str() {
            "QTI" | "qti" => "Qualcomm".to_string(),
            "Mediatek" | "MTK" | "mediatek" => "MediaTek".to_string(),
            other => capitalize(other),
        });
        return Some(match maker {
            Some(m) if !model.to_lowercase().starts_with(&m.to_lowercase()) => {
                format!("{} {}", m, model)
            }
            _ => model,
        });
    }
    prop("ro.hardware.chipname").or_else(|| prop("ro.board.platform"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn map(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let m: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        move |k: &str| m.get(k).cloned()
    }

    #[test]
    fn detects_termux_from_its_environment() {
        assert!(is_termux(&map(&[("TERMUX_VERSION", "0.118.1")])));
        assert!(is_termux(&map(&[(
            "PREFIX",
            "/data/data/com.termux/files/usr"
        )])));
        assert!(!is_termux(&map(&[("PREFIX", "/usr/local")])));
        assert!(!is_termux(&map(&[("TERMUX_VERSION", "")])));
        assert!(!is_termux(&map(&[])));
    }

    #[test]
    fn termux_prefix_and_name() {
        let env = map(&[("TERMUX_VERSION", "0.118.1")]);
        assert_eq!(
            termux_prefix(&env),
            Some(PathBuf::from("/data/data/com.termux/files/usr"))
        );
        assert_eq!(termux_name(&env), "Termux 0.118.1");
        let custom = map(&[("TERMUX_VERSION", "1"), ("PREFIX", "/x/usr")]);
        assert_eq!(termux_prefix(&custom), Some(PathBuf::from("/x/usr")));
        assert_eq!(termux_prefix(&map(&[])), None);
        assert_eq!(
            termux_name(&map(&[("PREFIX", "/data/data/com.termux/files/usr")])),
            "Termux"
        );
    }

    #[test]
    fn detects_wsl_versions() {
        let none = map(&[]);
        assert_eq!(
            wsl(&none, Some("5.15.153.1-microsoft-standard-WSL2")),
            Some(Wsl { version: Some(2) })
        );
        assert_eq!(
            wsl(&none, Some("4.19.104-microsoft-standard")),
            Some(Wsl { version: Some(2) })
        );
        assert_eq!(
            wsl(&none, Some("4.4.0-19041-Microsoft")),
            Some(Wsl { version: Some(1) })
        );
        assert_eq!(wsl(&none, Some("6.8.0-45-generic")), None);
        assert_eq!(wsl(&none, None), None);
        let env = map(&[("WSL_DISTRO_NAME", "Ubuntu")]);
        assert_eq!(wsl(&env, None), Some(Wsl { version: None }));
        assert_eq!(Wsl { version: Some(2) }.label(), "WSL2");
        assert_eq!(Wsl { version: None }.label(), "WSL");
    }

    #[test]
    fn android_names_from_properties() {
        let pixel = map(&[
            ("ro.build.version.release", "14"),
            ("ro.product.manufacturer", "Google"),
            ("ro.product.model", "Pixel 7"),
            ("ro.soc.manufacturer", "Google"),
            ("ro.soc.model", "Tensor G2"),
        ]);
        assert_eq!(android_version(&pixel), "Android 14");
        assert_eq!(android_device(&pixel).as_deref(), Some("Google Pixel 7"));
        assert_eq!(android_soc(&pixel).as_deref(), Some("Google Tensor G2"));

        let samsung = map(&[
            ("ro.product.manufacturer", "samsung"),
            ("ro.product.model", "SM-S911B"),
            ("ro.soc.manufacturer", "QTI"),
            ("ro.soc.model", "SM8550"),
        ]);
        assert_eq!(
            android_device(&samsung).as_deref(),
            Some("Samsung SM-S911B")
        );
        assert_eq!(android_soc(&samsung).as_deref(), Some("Qualcomm SM8550"));

        // Model already names the maker; old devices only have the platform.
        let old = map(&[
            ("ro.product.manufacturer", "Xiaomi"),
            ("ro.product.model", "Xiaomi 12"),
            ("ro.board.platform", "taro"),
        ]);
        assert_eq!(android_device(&old).as_deref(), Some("Xiaomi 12"));
        assert_eq!(android_soc(&old).as_deref(), Some("taro"));

        // Nothing readable (restricted or not Android): no guesses.
        let empty = map(&[]);
        assert_eq!(android_version(&empty), "Android");
        assert_eq!(android_device(&empty), None);
        assert_eq!(android_soc(&empty), None);
    }
}
