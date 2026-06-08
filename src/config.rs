//! Configuration model and loading.
//!
//! snapd config (snapctl) is the single source of truth. Every leaf is stored by
//! snapd as a string, so [`RawConfig`] mirrors that shape and the typed [`Config`]
//! is produced by overlaying the parsed values onto [`default_config`]. Outside a
//! snap (local `cargo run`), or before the configure hook has seeded anything,
//! `snapctl` fails and the defaults are used unchanged.

use std::collections::BTreeMap;
use std::process::Command;
use std::time::Duration;

use serde::Deserialize;

/// Weekday keys in display order (Monday first).
pub const WEEKDAYS: [&str; 7] = [
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
    "sunday",
];

/// One weekday's window. When `enabled`, the display is driven ON within
/// `[on, off)` and OFF outside it. When `on >= off` the window wraps past
/// midnight. When disabled, the day is left uncontrolled.
#[derive(Clone, Debug)]
pub struct DaySchedule {
    pub enabled: bool,
    pub on: String,  // "HH:MM"
    pub off: String, // "HH:MM"
}

#[derive(Clone, Debug)]
pub struct Config {
    pub schedule: BTreeMap<String, DaySchedule>,
    pub reconcile_interval: Duration,
    pub device: String, // e.g. /dev/cec0
    pub target: String, // CEC logical address of the display (0 = TV)
    pub osd_name: String,
    pub port: String,

    // When false, the web UI's HTTP listener is not started at all (no open
    // socket); the daemon runs schedule-only and is configured solely via
    // `snap set`. Read once at startup — toggling it needs a daemon restart.
    pub web_ui: bool,

    // HDMI port power cycling (Pi-specific). When enabled, the HDMI signal is
    // cut a few seconds after CEC standby and restored before CEC on, so the
    // display fully sleeps/wakes. The commands run via `sh -c`, so the exact
    // mechanism (DRM/KMS modetest, wlr-randr, …) is the operator's choice.
    pub hdmi_power: bool,
    pub hdmi_off_delay: Duration,
    pub hdmi_on_cmd: String,
    pub hdmi_off_cmd: String,
}

pub fn default_config() -> Config {
    let mut schedule = BTreeMap::new();
    for d in WEEKDAYS {
        let weekday = d != "saturday" && d != "sunday";
        schedule.insert(
            d.to_string(),
            DaySchedule {
                enabled: weekday,
                on: "08:00".to_string(),
                off: "18:00".to_string(),
            },
        );
    }
    Config {
        schedule,
        reconcile_interval: Duration::from_secs(60),
        device: "/dev/cec0".to_string(),
        target: "0".to_string(),
        osd_name: "kiosk".to_string(),
        port: "8088".to_string(),
        web_ui: true,
        hdmi_power: false,
        hdmi_off_delay: Duration::from_secs(5),
        hdmi_on_cmd: "$SNAP/bin/hdmi-power on".to_string(),
        hdmi_off_cmd: "$SNAP/bin/hdmi-power off".to_string(),
    }
}

/// Mirrors the JSON shape returned by `snapctl get -d ...`. snapd stores every
/// leaf as a string, so all fields are strings and parsed afterwards.
#[derive(Deserialize, Default)]
struct RawDay {
    #[serde(default)]
    enabled: String,
    #[serde(default)]
    on: String,
    #[serde(default)]
    off: String,
}

#[derive(Deserialize, Default)]
struct RawConfig {
    #[serde(default)]
    schedule: BTreeMap<String, RawDay>,
    #[serde(rename = "reconcile-interval", default)]
    reconcile_interval: String,
    #[serde(rename = "cec-device", default)]
    device: String,
    #[serde(rename = "cec-target", default)]
    target: String,
    #[serde(rename = "osd-name", default)]
    osd_name: String,
    #[serde(default)]
    port: String,
    #[serde(rename = "web-ui", default)]
    web_ui: String,
    #[serde(rename = "hdmi-power", default)]
    hdmi_power: String,
    #[serde(rename = "hdmi-off-delay", default)]
    hdmi_off_delay: String,
    #[serde(rename = "hdmi-on-cmd", default)]
    hdmi_on_cmd: String,
    #[serde(rename = "hdmi-off-cmd", default)]
    hdmi_off_cmd: String,
}

/// Reads snapd config and overlays it on the defaults.
pub fn load_config() -> Config {
    let mut cfg = default_config();

    let output = Command::new("snapctl")
        .args([
            "get",
            "-d",
            "schedule",
            "reconcile-interval",
            "cec-device",
            "cec-target",
            "osd-name",
            "port",
            "web-ui",
            "hdmi-power",
            "hdmi-off-delay",
            "hdmi-on-cmd",
            "hdmi-off-cmd",
        ])
        .output();

    let stdout = match output {
        Ok(o) if o.status.success() => o.stdout,
        _ => return cfg,
    };

    let raw: RawConfig = match serde_json::from_slice(&stdout) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("config: parse snapctl output: {e}");
            return cfg;
        }
    };

    for d in WEEKDAYS {
        if let Some(rd) = raw.schedule.get(d) {
            if let Some(ds) = cfg.schedule.get_mut(d) {
                ds.enabled = rd.enabled == "true";
                if valid_hhmm(&rd.on) {
                    ds.on = rd.on.clone();
                }
                if valid_hhmm(&rd.off) {
                    ds.off = rd.off.clone();
                }
            }
        }
    }

    if let Ok(n) = raw.reconcile_interval.parse::<u64>() {
        if n > 0 {
            cfg.reconcile_interval = Duration::from_secs(n);
        }
    }
    if !raw.device.is_empty() {
        cfg.device = raw.device;
    }
    if !raw.target.is_empty() {
        cfg.target = raw.target;
    }
    if !raw.osd_name.is_empty() {
        cfg.osd_name = raw.osd_name;
    }
    if !raw.port.is_empty() {
        cfg.port = raw.port;
    }
    // Defaults on (only an explicit "false" disables it).
    if !raw.web_ui.is_empty() {
        cfg.web_ui = raw.web_ui != "false";
    }
    cfg.hdmi_power = raw.hdmi_power == "true";
    if let Ok(n) = raw.hdmi_off_delay.parse::<u64>() {
        cfg.hdmi_off_delay = Duration::from_secs(n);
    }
    if !raw.hdmi_on_cmd.is_empty() {
        cfg.hdmi_on_cmd = raw.hdmi_on_cmd;
    }
    if !raw.hdmi_off_cmd.is_empty() {
        cfg.hdmi_off_cmd = raw.hdmi_off_cmd;
    }

    cfg
}

/// Reports whether `s` is a valid `HH:MM` (00:00..=23:59), i.e. it matches
/// `^([01]\d|2[0-3]):[0-5]\d$`.
pub fn valid_hhmm(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 5 || b[2] != b':' {
        return false;
    }
    let h: u32 = match s[0..2].parse() {
        Ok(h) => h,
        Err(_) => return false,
    };
    let m: u32 = match s[3..5].parse() {
        Ok(m) => m,
        Err(_) => return false,
    };
    h < 24 && m < 60
}

/// Minutes since midnight for a valid `HH:MM`, else `None`.
pub fn minutes_of_day(hm: &str) -> Option<i32> {
    if !valid_hhmm(hm) {
        return None;
    }
    let h: i32 = hm[0..2].parse().ok()?;
    let m: i32 = hm[3..5].parse().ok()?;
    Some(h * 60 + m)
}
