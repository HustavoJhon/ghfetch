//! Local system information.
//!
//! Everything here is read from the kernel / filesystem directly. Subprocesses
//! are only used as a last resort on platforms without a file-based source.

use crate::platform;
use crate::process;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Default)]
pub struct SystemInfo {
    pub os_pretty: String,
    pub arch: String,
    pub kernel: String,
    pub hostname: String,
    /// Device model (Android phones and tablets).
    pub device: String,
    pub cpu: String,
    pub gpu: String,
    pub ram_used: u64,
    pub ram_total: u64,
    pub disk_used: u64,
    pub disk_total: u64,
    /// Which filesystem the disk figures describe ("/", "/data", "C:").
    pub disk_label: String,
    pub shell: String,
    pub terminal: String,
    pub desktop_env: String,
    pub wm: String,
    pub resolution: String,
    pub uptime: String,
    pub packages: String,
}

pub fn gather() -> SystemInfo {
    use sysinfo::{CpuRefreshKind, MemoryRefreshKind, RefreshKind, System};

    let sys = System::new_with_specifics(
        RefreshKind::new()
            .with_memory(MemoryRefreshKind::new().with_ram())
            .with_cpu(CpuRefreshKind::new()),
    );

    let env = |k: &str| std::env::var(k).ok();
    let termux = platform::termux_prefix(&env);
    let ancestors = process::ancestors();
    let (disk_path, disk_label) = disk_target(termux.is_some());
    let (disk_used, disk_total) = disk_usage(&disk_path);
    let wm = window_manager();
    let desktop_env = desktop_env();

    let cpu = cpu_name(&sys);
    SystemInfo {
        os_pretty: os_pretty(),
        arch: std::env::consts::ARCH.to_string(),
        kernel: System::kernel_version().unwrap_or_else(unknown),
        hostname: System::host_name().unwrap_or_else(unknown),
        device: device(),
        gpu: gpu(&cpu),
        cpu,
        ram_used: sys.used_memory(),
        ram_total: sys.total_memory(),
        disk_used,
        disk_total,
        disk_label,
        shell: shell(ancestors),
        terminal: terminal(ancestors, termux.is_some()),
        desktop_env,
        wm,
        resolution: resolution(),
        uptime: format_uptime(System::uptime()),
        packages: packages(termux.as_deref()),
    }
}

fn unknown() -> String {
    "Unknown".to_string()
}

// ---------------------------------------------------------------- OS

fn os_pretty() -> String {
    use sysinfo::System;
    if cfg!(target_os = "android") {
        return platform::android_version(&platform::android_prop);
    }
    if cfg!(target_os = "linux") {
        let name = ["/etc/os-release", "/usr/lib/os-release"]
            .iter()
            .find_map(|p| parse_os_release(&std::fs::read_to_string(p).ok()?))
            .unwrap_or_else(|| "Linux".to_string());
        return match platform::detect_wsl() {
            Some(wsl) => format!("{} ({})", name, wsl.label()),
            None => name,
        };
    }
    if cfg!(target_os = "macos") {
        // sysinfo names the kernel ("Darwin"), not the product.
        return match System::os_version() {
            Some(v) => format!("macOS {}", v),
            None => "macOS".to_string(),
        };
    }
    if cfg!(windows) {
        // "Windows 11 Pro"
        if let Some(v) = System::long_os_version() {
            return v;
        }
    }
    let name = System::name().unwrap_or_else(unknown);
    match System::os_version() {
        Some(v) => format!("{} {}", name, v),
        None => name,
    }
}

/// Phone or tablet model; other platforms leave it unknown.
fn device() -> String {
    if cfg!(target_os = "android") {
        if let Some(d) = platform::android_device(&platform::android_prop) {
            return d;
        }
    }
    unknown()
}

pub fn parse_os_release(contents: &str) -> Option<String> {
    let mut name = None;
    let mut pretty = None;
    for line in contents.lines() {
        if let Some(v) = line.strip_prefix("PRETTY_NAME=") {
            pretty = Some(v.trim_matches('"').to_string());
        } else if let Some(v) = line.strip_prefix("NAME=") {
            name = Some(v.trim_matches('"').to_string());
        }
    }
    pretty.or(name).filter(|s| !s.is_empty())
}

// ---------------------------------------------------------------- CPU

fn cpu_name(sys: &sysinfo::System) -> String {
    let cpus = sys.cpus();
    let brand = cpus
        .first()
        .map(|c| clean_cpu_brand(c.brand()))
        .filter(|b| !b.is_empty());
    // On Android the SoC says more than the first core's ARM part name.
    let soc = || platform::android_soc(&platform::android_prop);
    let name = if cfg!(target_os = "android") {
        soc().or(brand)
    } else {
        brand
    }
    .or_else(|| {
        std::fs::read_to_string("/proc/cpuinfo")
            .ok()
            .and_then(|c| parse_cpuinfo_model(&c))
    });
    match name {
        Some(n) if !cpus.is_empty() => format!("{} ({})", n, cpus.len()),
        Some(n) => n,
        None => unknown(),
    }
}

/// CPU name from /proc/cpuinfo on ARM and other boards where sysinfo finds
/// no brand string.
pub fn parse_cpuinfo_model(cpuinfo: &str) -> Option<String> {
    let value = |key: &str| {
        cpuinfo.lines().find_map(|l| {
            let (k, v) = l.split_once(':')?;
            (k.trim() == key)
                .then(|| v.trim().to_string())
                .filter(|v| !v.is_empty())
        })
    };
    ["model name", "Hardware", "cpu model", "Processor", "Model"]
        .iter()
        .find_map(|k| value(k))
        .map(|v| clean_cpu_brand(&v))
}

pub fn clean_cpu_brand(brand: &str) -> String {
    let mut s = brand
        .replace("(R)", "")
        .replace("(TM)", "")
        .replace("(tm)", "")
        .replace(" CPU", "")
        .replace(" Processor", "");
    if let Some(at) = s.find(" @ ") {
        s.truncate(at);
    }
    for suffix in [" with Radeon Graphics", " w/ Radeon Graphics"] {
        if let Some(pos) = s.find(suffix) {
            s.truncate(pos);
        }
    }
    s.split_whitespace()
        .filter(|w| {
            // "6-Core", "8-Core" ... add nothing next to the thread count.
            !w.strip_suffix("-Core")
                .is_some_and(|n| n.chars().all(|c| c.is_ascii_digit()))
        })
        .collect::<Vec<_>>()
        .join(" ")
}

// ---------------------------------------------------------------- GPU

#[cfg_attr(not(target_os = "macos"), allow(unused_variables))]
fn gpu(cpu: &str) -> String {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    {
        let names = linux_gpus();
        if !names.is_empty() {
            return names.join(", ");
        }
        if let Some(name) = lspci_gpu() {
            return name;
        }
    }
    #[cfg(target_os = "macos")]
    {
        // Apple Silicon: the GPU is part of the chip ("Apple M2 (8)"), so
        // the slow system_profiler call is only needed on Intel Macs.
        if cpu.starts_with("Apple ") {
            return cpu.split(" (").next().unwrap_or(cpu).to_string();
        }
        if let Ok(out) = Command::new("system_profiler")
            .arg("SPDisplaysDataType")
            .output()
        {
            let s = String::from_utf8_lossy(&out.stdout);
            for line in s.lines() {
                if let Some(v) = line.trim().strip_prefix("Chipset Model:") {
                    return v.trim().to_string();
                }
            }
        }
    }
    unknown()
}

/// GPUs from `/sys/bus/pci/devices`, named through the hwdata `pci.ids` file.
#[cfg(any(target_os = "linux", target_os = "android"))]
fn linux_gpus() -> Vec<String> {
    let Ok(entries) = std::fs::read_dir("/sys/bus/pci/devices") else {
        return Vec::new();
    };
    let mut ids: Vec<(u16, u16)> = Vec::new();
    for entry in entries.flatten() {
        let dir = entry.path();
        let class = read_trim(&dir.join("class")).unwrap_or_default();
        // 0x03xxxx = display controller (VGA, 3D, other).
        if !class.starts_with("0x03") {
            continue;
        }
        let vendor = read_hex(&dir.join("vendor"));
        let device = read_hex(&dir.join("device"));
        if let (Some(v), Some(d)) = (vendor, device) {
            if !ids.contains(&(v, d)) {
                ids.push((v, d));
            }
        }
    }
    if ids.is_empty() {
        return Vec::new();
    }
    let db = [
        "/usr/share/hwdata/pci.ids",
        "/usr/share/misc/pci.ids",
        "/usr/share/pci.ids",
    ]
    .iter()
    .find_map(|p| std::fs::read_to_string(p).ok());
    ids.iter()
        .map(|&(v, d)| {
            db.as_deref()
                .and_then(|db| pci_lookup(db, v, d))
                .map(|(vendor, device)| pretty_gpu_name(&vendor, &device))
                .unwrap_or_else(|| format!("{} [{:04x}:{:04x}]", vendor_short(v, ""), v, d))
        })
        .collect()
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn read_hex(path: &Path) -> Option<u16> {
    let s = read_trim(path)?;
    u16::from_str_radix(s.trim_start_matches("0x"), 16).ok()
}

#[cfg_attr(not(any(target_os = "linux", target_os = "android")), allow(dead_code))]
fn read_trim(path: &Path) -> Option<String> {
    std::fs::read_to_string(path)
        .ok()
        .map(|s| s.trim().to_string())
}

#[cfg_attr(not(any(target_os = "linux", target_os = "android")), allow(dead_code))]
/// Looks up `(vendor name, device name)` in a pci.ids database.
pub fn pci_lookup(db: &str, vendor: u16, device: u16) -> Option<(String, String)> {
    let vendor_hex = format!("{:04x}", vendor);
    let device_hex = format!("{:04x}", device);
    let mut vendor_name: Option<&str> = None;
    for line in db.lines() {
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        if !line.starts_with('\t') {
            if vendor_name.is_some() {
                break; // left the vendor block without finding the device
            }
            if line.starts_with(&vendor_hex) {
                vendor_name = Some(line[4..].trim());
            }
            continue;
        }
        if let Some(vn) = vendor_name {
            if !line.starts_with("\t\t") {
                let rest = &line[1..];
                if rest.starts_with(&device_hex) {
                    return Some((vn.to_string(), rest[4..].trim().to_string()));
                }
            }
        }
    }
    vendor_name.map(|vn| (vn.to_string(), format!("Device {}", device_hex)))
}

#[cfg_attr(not(any(target_os = "linux", target_os = "android")), allow(dead_code))]
fn vendor_short(id: u16, fallback: &str) -> String {
    match id {
        0x10de => "NVIDIA".into(),
        0x1002 | 0x1022 => "AMD".into(),
        0x8086 => "Intel".into(),
        0x15ad => "VMware".into(),
        0x1af4 => "Virtio".into(),
        0x1234 => "QEMU".into(),
        _ if !fallback.is_empty() => fallback.into(),
        _ => "GPU".into(),
    }
}

#[cfg_attr(not(any(target_os = "linux", target_os = "android")), allow(dead_code))]
/// "NVIDIA Corporation" + "GA106 [GeForce RTX 3060]" -> "NVIDIA GeForce RTX 3060".
pub fn pretty_gpu_name(vendor: &str, device: &str) -> String {
    let vendor = if vendor.contains("NVIDIA") {
        "NVIDIA"
    } else if vendor.contains("AMD") || vendor.contains("ATI") {
        "AMD"
    } else if vendor.contains("Intel") {
        "Intel"
    } else {
        vendor
            .split_whitespace()
            .next()
            .unwrap_or(vendor)
            .trim_end_matches(',')
    };
    let model = match (device.find('['), device.rfind(']')) {
        (Some(a), Some(b)) if b > a => &device[a + 1..b],
        _ => device,
    };
    // Some entries list several marketing names: "Radeon RX 6600/6600 XT".
    let model = model.trim();
    if model.starts_with(vendor) {
        model.to_string()
    } else {
        format!("{} {}", vendor, model)
    }
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn lspci_gpu() -> Option<String> {
    let out = Command::new("lspci").arg("-mm").output().ok()?;
    let s = String::from_utf8_lossy(&out.stdout);
    for line in s.lines() {
        if line.contains("VGA") || line.contains("3D") || line.contains("Display") {
            let parts: Vec<&str> = line.split('"').collect();
            if parts.len() >= 6 {
                return Some(pretty_gpu_name(parts[3], parts[5]));
            }
        }
    }
    None
}

// ---------------------------------------------------------------- Disk

/// The filesystem to report and its label. In Termux the root filesystem
/// is Android's read-only system partition; the user's data lives on
/// `/data`, where the Termux home is. On macOS "/" is the sealed system
/// volume and user files are on the Data volume.
fn disk_target(termux: bool) -> (PathBuf, String) {
    if cfg!(windows) {
        let drive = std::env::var("SystemDrive")
            .ok()
            .filter(|d| !d.is_empty())
            .unwrap_or_else(|| "C:".to_string());
        return (PathBuf::from(format!("{}\\", drive)), drive);
    }
    if termux {
        if let Some(home) = dirs::home_dir() {
            return (home, "/data".to_string());
        }
    }
    if cfg!(target_os = "macos") {
        let data = PathBuf::from("/System/Volumes/Data");
        if data.is_dir() {
            return (data, "/".to_string());
        }
    }
    (PathBuf::from("/"), "/".to_string())
}

#[cfg(unix)]
fn disk_usage(path: &Path) -> (u64, u64) {
    use std::os::unix::ffi::OsStrExt;
    let Ok(path) = std::ffi::CString::new(path.as_os_str().as_bytes()) else {
        return (0, 0);
    };
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: `path` is a valid NUL-terminated string and `st` is a properly
    // sized, writable statvfs struct.
    if unsafe { libc::statvfs(path.as_ptr(), &mut st) } != 0 {
        return (0, 0);
    }
    let frsize = st.f_frsize as u64;
    let total = st.f_blocks as u64 * frsize;
    let free = st.f_bfree as u64 * frsize;
    (total.saturating_sub(free), total)
}

/// Windows: the volume mounted at `path` (the system drive), else the
/// first one listed.
#[cfg(not(unix))]
fn disk_usage(path: &Path) -> (u64, u64) {
    let disks = sysinfo::Disks::new_with_refreshed_list();
    let want = path.to_string_lossy().to_ascii_uppercase();
    let list = disks.list();
    list.iter()
        .find(|d| d.mount_point().to_string_lossy().to_ascii_uppercase() == want)
        .or_else(|| list.first())
        .map(|d| {
            (
                d.total_space().saturating_sub(d.available_space()),
                d.total_space(),
            )
        })
        .unwrap_or((0, 0))
}

// ---------------------------------------------------------------- Shell / terminal

fn shell(ancestors: &[String]) -> String {
    if let Some(sh) = process::parent_shell(ancestors) {
        return sh;
    }
    std::env::var("SHELL")
        .ok()
        .map(|s| process::normalize_name(&s).to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(unknown)
}

fn terminal(ancestors: &[String], termux: bool) -> String {
    let env = |k: &str| std::env::var(k).ok();
    if let Some(tp) = env("TERM_PROGRAM") {
        return pretty_terminal_name(&tp);
    }
    if termux {
        return platform::termux_name(&env);
    }
    if let Some(name) = process::terminal_ancestor(ancestors) {
        return pretty_terminal_name(&name);
    }
    // No terminal in the process tree (WSL, a Windows console, a login
    // on a virtual console): use what the environment identifies.
    let kind = crate::terminal::detect_kind(&env, ancestors);
    if kind != crate::terminal::TerminalKind::Unknown {
        return kind.name().to_string();
    }
    match env("TERM").filter(|t| !t.is_empty()) {
        Some(term) => term,
        None if cfg!(windows) => "Windows Console".to_string(),
        None => unknown(),
    }
}

pub fn pretty_terminal_name(raw: &str) -> String {
    let lower = raw.to_ascii_lowercase();
    let pretty = match lower.as_str() {
        "kitty" => "kitty",
        "foot" | "footclient" => "foot",
        "alacritty" => "Alacritty",
        "ghostty" => "Ghostty",
        "wezterm" | "wezterm-gui" => "WezTerm",
        "iterm.app" => "iTerm2",
        "apple_terminal" => "Terminal.app",
        "vscode" | "code" => "VS Code",
        "konsole" => "Konsole",
        "gnome-terminal-" | "gnome-terminal-server" => "GNOME Terminal",
        "xterm" => "xterm",
        "tmux" | "tmux: server" => "tmux",
        "sshd" | "sshd-session" => "SSH",
        "com.termux" => "Termux",
        "windowsterminal" | "openconsole" => "Windows Terminal",
        "conhost" => "Windows Console",
        _ => return raw.to_string(),
    };
    pretty.to_string()
}

// ---------------------------------------------------------------- Desktop

fn window_manager() -> String {
    let has = |k: &str| std::env::var_os(k).is_some();
    if has("HYPRLAND_INSTANCE_SIGNATURE") {
        return "Hyprland".into();
    }
    if has("SWAYSOCK") {
        return "Sway".into();
    }
    if has("NIRI_SOCKET") {
        return "niri".into();
    }
    if cfg!(target_os = "macos") {
        return "Quartz Compositor".into();
    }
    if let Ok(de) = std::env::var("XDG_CURRENT_DESKTOP") {
        if !de.is_empty() {
            return de;
        }
    }
    #[cfg(any(target_os = "linux", target_os = "android"))]
    if has("DISPLAY") && !has("WAYLAND_DISPLAY") {
        if let Ok(out) = Command::new("wmctrl").arg("-m").output() {
            let s = String::from_utf8_lossy(&out.stdout);
            for line in s.lines() {
                if let Some(v) = line.strip_prefix("Name:") {
                    return v.trim().to_string();
                }
            }
        }
    }
    unknown()
}

fn desktop_env() -> String {
    for key in ["XDG_CURRENT_DESKTOP", "DESKTOP_SESSION"] {
        if let Ok(v) = std::env::var(key) {
            if !v.is_empty() {
                return v;
            }
        }
    }
    if cfg!(target_os = "macos") {
        return "Aqua".into();
    }
    unknown()
}

fn resolution() -> String {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    {
        let modes = drm_modes();
        if !modes.is_empty() {
            return modes.join(", ");
        }
    }
    unknown()
}

/// Preferred mode of each connected DRM output.
#[cfg(any(target_os = "linux", target_os = "android"))]
fn drm_modes() -> Vec<String> {
    let Ok(entries) = std::fs::read_dir("/sys/class/drm") else {
        return Vec::new();
    };
    let mut outputs: Vec<(String, String)> = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.contains('-') {
            continue;
        }
        let dir = entry.path();
        if read_trim(&dir.join("status")).as_deref() != Some("connected") {
            continue;
        }
        if let Some(mode) = read_trim(&dir.join("modes"))
            .and_then(|m| m.lines().next().map(str::to_string))
            .filter(|m| !m.is_empty())
        {
            outputs.push((name, mode));
        }
    }
    outputs.sort();
    outputs.into_iter().map(|(_, m)| m).collect()
}

// ---------------------------------------------------------------- Packages

fn packages(termux: Option<&Path>) -> String {
    let mut counts: Vec<(usize, &str)> = Vec::new();
    let mut push = |n: usize, name| {
        if n > 0 {
            counts.push((n, name));
        }
    };

    if let Some(prefix) = termux {
        // Termux keeps its own package databases under $PREFIX (apt or
        // pacman flavour); the Android system has none.
        push(
            count_matching_lines(prefix.join("var/lib/dpkg/status"), |l| {
                l == "Status: install ok installed"
            }),
            "dpkg",
        );
        push(count_dirs(prefix.join("var/lib/pacman/local")), "pacman");
    } else if cfg!(target_os = "linux") {
        push(count_dirs("/var/lib/pacman/local"), "pacman");
        push(
            count_matching_lines("/var/lib/dpkg/status", |l| {
                l == "Status: install ok installed"
            }),
            "dpkg",
        );
        push(
            count_matching_lines("/lib/apk/db/installed", |l| l.starts_with("P:")),
            "apk",
        );
        if Path::new("/var/lib/rpm").is_dir() {
            push(count_command_lines("rpm", &["-qa"]), "rpm");
        }
        if Path::new("/var/db/xbps").is_dir() {
            push(count_command_lines("xbps-query", &["-l"]), "xbps");
        }
        let home = dirs::home_dir().unwrap_or_default();
        push(
            count_dirs("/var/lib/flatpak/app") + count_dirs(home.join(".local/share/flatpak/app")),
            "flatpak",
        );
        push(
            std::fs::read_dir("/snap")
                .map(|d| {
                    d.flatten()
                        .filter(|e| {
                            let n = e.file_name();
                            n != "bin" && n != "README" && e.path().is_dir()
                        })
                        .count()
                })
                .unwrap_or(0),
            "snap",
        );
    } else if cfg!(target_os = "macos") {
        push(
            count_dirs("/opt/homebrew/Cellar") + count_dirs("/usr/local/Cellar"),
            "brew",
        );
        push(
            count_dirs("/opt/homebrew/Caskroom") + count_dirs("/usr/local/Caskroom"),
            "brew-cask",
        );
    } else if cfg!(any(target_os = "openbsd", target_os = "netbsd")) {
        push(count_dirs("/var/db/pkg"), "pkg");
    } else if cfg!(windows) {
        let env = |k: &str| std::env::var_os(k).map(PathBuf::from);
        let home = dirs::home_dir().unwrap_or_default();
        let scoop = env("SCOOP").unwrap_or_else(|| home.join("scoop"));
        // Scoop lists itself among its apps.
        push(count_dirs(scoop.join("apps")).saturating_sub(1), "scoop");
        let choco =
            env("ChocolateyInstall").unwrap_or_else(|| PathBuf::from(r"C:\ProgramData\chocolatey"));
        push(count_dirs(choco.join("lib")), "choco");
    }

    if counts.is_empty() {
        return unknown();
    }
    counts
        .iter()
        .map(|(n, name)| format!("{} ({})", n, name))
        .collect::<Vec<_>>()
        .join(", ")
}

fn count_dirs<P: AsRef<Path>>(path: P) -> usize {
    std::fs::read_dir(path)
        .map(|d| {
            d.flatten()
                .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
                .count()
        })
        .unwrap_or(0)
}

fn count_matching_lines<P: AsRef<Path>>(path: P, pred: impl Fn(&str) -> bool) -> usize {
    std::fs::read_to_string(path)
        .map(|s| s.lines().filter(|l| pred(l)).count())
        .unwrap_or(0)
}

fn count_command_lines(cmd: &str, args: &[&str]) -> usize {
    Command::new(cmd)
        .args(args)
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).lines().count())
        .unwrap_or(0)
}

// ---------------------------------------------------------------- Formatting

pub fn format_uptime(secs: u64) -> String {
    let days = secs / 86400;
    let hours = (secs % 86400) / 3600;
    let mins = (secs % 3600) / 60;
    if days > 0 {
        format!("{}d {}h {}m", days, hours, mins)
    } else if hours > 0 {
        format!("{}h {}m", hours, mins)
    } else {
        format!("{}m", mins)
    }
}

pub fn format_bytes(bytes: u64) -> String {
    let units = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut size = bytes as f64;
    let mut unit_idx = 0;
    while size >= 1024.0 && unit_idx < units.len() - 1 {
        size /= 1024.0;
        unit_idx += 1;
    }
    format!("{:.1} {}", size, units[unit_idx])
}

pub fn percent(used: u64, total: u64) -> u8 {
    if total == 0 {
        return 0;
    }
    ((used as f64 / total as f64) * 100.0).round().min(100.0) as u8
}

impl SystemInfo {
    pub fn ram_used_str(&self) -> String {
        format_bytes(self.ram_used)
    }

    pub fn ram_total_str(&self) -> String {
        format_bytes(self.ram_total)
    }

    pub fn disk_used_str(&self) -> String {
        format_bytes(self.disk_used)
    }

    pub fn disk_total_str(&self) -> String {
        format_bytes(self.disk_total)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn os_release_prefers_pretty_name() {
        let s = "NAME=\"Arch Linux\"\nPRETTY_NAME=\"Arch Linux\"\nID=arch\n";
        assert_eq!(parse_os_release(s).as_deref(), Some("Arch Linux"));
        assert_eq!(parse_os_release("NAME=Foo\n").as_deref(), Some("Foo"));
        assert_eq!(parse_os_release("ID=x\n"), None);
    }

    #[test]
    fn cleans_cpu_brand() {
        assert_eq!(
            clean_cpu_brand("Intel(R) Core(TM) i7-8550U CPU @ 1.80GHz"),
            "Intel Core i7-8550U"
        );
        assert_eq!(
            clean_cpu_brand("AMD Ryzen 7 5800H with Radeon Graphics"),
            "AMD Ryzen 7 5800H"
        );
        assert_eq!(
            clean_cpu_brand("AMD Ryzen 5 3600 6-Core Processor"),
            "AMD Ryzen 5 3600"
        );
    }

    #[test]
    fn pci_lookup_finds_device_in_vendor_block() {
        let db = "# comment\n10de  NVIDIA Corporation\n\t2504  GA106 [GeForce RTX 3060 Lite Hash Rate]\n\t\t1234 5678  Subsystem\n1002  Advanced Micro Devices, Inc. [AMD/ATI]\n\t73ff  Navi 23 [Radeon RX 6600/6600 XT/6600M]\n";
        let (v, d) = pci_lookup(db, 0x10de, 0x2504).unwrap();
        assert_eq!(
            pretty_gpu_name(&v, &d),
            "NVIDIA GeForce RTX 3060 Lite Hash Rate"
        );
        let (v, d) = pci_lookup(db, 0x1002, 0x73ff).unwrap();
        assert_eq!(pretty_gpu_name(&v, &d), "AMD Radeon RX 6600/6600 XT/6600M");
        assert!(pci_lookup(db, 0x8086, 0x0001).is_none());
    }

    #[test]
    fn cpu_model_from_cpuinfo() {
        let pi = "processor\t: 0\nBogoMIPS\t: 108.00\nHardware\t: BCM2835\nModel\t\t: Raspberry Pi 4 Model B Rev 1.4\n";
        assert_eq!(parse_cpuinfo_model(pi).as_deref(), Some("BCM2835"));
        let x86 = "processor\t: 0\nmodel name\t: Intel(R) Core(TM) i5-8250U CPU @ 1.60GHz\n";
        assert_eq!(
            parse_cpuinfo_model(x86).as_deref(),
            Some("Intel Core i5-8250U")
        );
        assert_eq!(parse_cpuinfo_model("processor\t: 0\nHardware\t:\n"), None);
        assert_eq!(parse_cpuinfo_model(""), None);
    }

    #[test]
    fn missing_sources_count_as_nothing() {
        let nowhere = Path::new("/nonexistent/ghfetch");
        assert_eq!(count_dirs(nowhere), 0);
        assert_eq!(count_matching_lines(nowhere.join("status"), |_| true), 0);
        assert_eq!(count_command_lines("ghfetch-no-such-command", &[]), 0);
        assert_eq!(packages(Some(nowhere)), "Unknown");
    }

    #[test]
    fn pretty_names_for_known_terminals() {
        assert_eq!(pretty_terminal_name("ghostty"), "Ghostty");
        assert_eq!(pretty_terminal_name("foot"), "foot");
        assert_eq!(pretty_terminal_name("weird"), "weird");
    }

    #[test]
    fn formats_values() {
        assert_eq!(format_uptime(90061), "1d 1h 1m");
        assert_eq!(format_bytes(1536), "1.5 KiB");
        assert_eq!(percent(1, 4), 25);
        assert_eq!(percent(1, 0), 0);
    }
}
