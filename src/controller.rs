//! Daemon state machine: applies the desired display state, supports manual
//! overrides, and reconciles against the schedule.

use std::path::Path;
use std::sync::Mutex;
use std::thread::sleep;

use chrono::{DateTime, Local};

use crate::cec::{claim, run_cec, run_shell};
use crate::config::Config;
use crate::schedule::{desired_state, next_boundary};

pub fn bool_state(on: bool) -> &'static str {
    if on {
        "on"
    } else {
        "off"
    }
}

/// Read-only view of the controller state for the web UI.
pub struct StatusView {
    pub last_applied: String,
    pub last_error: String,
    pub last_command: String,
    pub device_present: bool,
    pub override_until: String,
}

struct State {
    last_applied: Option<bool>, // None = unknown, else last state we transmitted
    last_error: String,
    last_command: Option<DateTime<Local>>,
    device_present: bool,
    override_until: Option<DateTime<Local>>,
}

pub struct Controller {
    state: Mutex<State>,
}

impl Controller {
    pub fn new() -> Self {
        Controller {
            state: Mutex::new(State {
                last_applied: None,
                last_error: String::new(),
                last_command: None,
                device_present: false,
                override_until: None,
            }),
        }
    }

    pub fn snapshot(&self) -> StatusView {
        let s = self.state.lock().unwrap();
        let last_applied = match s.last_applied {
            Some(on) => bool_state(on).to_string(),
            None => "unknown".to_string(),
        };
        let last_command = s
            .last_command
            .map(|t| t.format("%a %Y-%m-%d %H:%M:%S %Z").to_string())
            .unwrap_or_default();
        let override_until = match s.override_until {
            Some(t) if t > Local::now() => t.format("%a %H:%M").to_string(),
            _ => String::new(),
        };
        StatusView {
            last_applied,
            last_error: s.last_error.clone(),
            last_command,
            device_present: s.device_present,
            override_until,
        }
    }

    /// Sends the on/standby command, claiming a logical address and retrying once
    /// if the first attempt fails.
    fn transmit_cec(&self, cfg: &Config, on: bool) -> Result<(), String> {
        let args: Vec<&str> = if on {
            vec!["--to", &cfg.target, "--image-view-on"]
        } else {
            vec!["--to", &cfg.target, "--standby"]
        };
        let mut result = run_cec(&cfg.device, &args);
        if result.is_err() {
            if let Err(e) = claim(cfg) {
                eprintln!("cec: reclaim after failure: {e}");
            }
            result = run_cec(&cfg.device, &args);
        }
        result
    }

    /// Drives the display to the desired state. When HDMI power cycling is
    /// enabled the signal is restored before waking (so HPD is up first) and cut
    /// a few seconds after standby (so the TV acts on CEC before the link drops).
    pub fn apply(&self, cfg: &Config, on: bool) -> Result<(), String> {
        let mut errs: Vec<String> = Vec::new();

        if on {
            if cfg.hdmi_power && !cfg.hdmi_on_cmd.is_empty() {
                if let Err(e) = run_shell(&cfg.hdmi_on_cmd) {
                    eprintln!("hdmi: on: {e}");
                    errs.push(format!("hdmi on: {e}"));
                }
            }
            if let Err(e) = self.transmit_cec(cfg, true) {
                errs.push(e);
            }
        } else {
            if let Err(e) = self.transmit_cec(cfg, false) {
                errs.push(e);
            }
            if cfg.hdmi_power && !cfg.hdmi_off_cmd.is_empty() {
                sleep(cfg.hdmi_off_delay);
                if let Err(e) = run_shell(&cfg.hdmi_off_cmd) {
                    eprintln!("hdmi: off: {e}");
                    errs.push(format!("hdmi off: {e}"));
                }
            }
        }

        {
            let mut s = self.state.lock().unwrap();
            s.last_command = Some(Local::now());
            if errs.is_empty() {
                s.last_error.clear();
                s.last_applied = Some(on); // only record success so reconcile retries failures
            } else {
                s.last_error = errs.join("; ");
            }
        }

        if !errs.is_empty() {
            let e = errs.join("; ");
            eprintln!("apply {}: {e}", bool_state(on));
            return Err(e);
        }
        println!("display {}", bool_state(on));
        Ok(())
    }

    /// Applies a state immediately and suppresses the scheduler until the next
    /// scheduled transition, so a manual choice isn't reverted on the next tick.
    pub fn manual(&self, cfg: &Config, on: bool) -> Result<(), String> {
        let result = self.apply(cfg, on);
        let boundary = next_boundary(cfg, Local::now());
        self.state.lock().unwrap().override_until = Some(boundary);
        result
    }

    /// Enforces the schedule's desired state unless a manual override is still in
    /// effect.
    pub fn reconcile(&self, cfg: &Config) {
        let present = Path::new(&cfg.device).exists();

        let (overridden, last) = {
            let mut s = self.state.lock().unwrap();
            s.device_present = present;
            let overridden = s.override_until.is_some_and(|t| t > Local::now());
            (overridden, s.last_applied)
        };

        if overridden {
            return;
        }

        let (control, on) = desired_state(cfg, Local::now());
        if !control {
            return; // day not under schedule control
        }
        if last == Some(on) {
            return; // already in the desired state
        }
        let _ = self.apply(cfg, on);
    }
}
