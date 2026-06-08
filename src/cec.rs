//! CEC control and operator-supplied HDMI-power shell-outs.

use std::io::Read;
use std::process::{Command, Stdio};
use std::time::Duration;

use wait_timeout::ChildExt;

use crate::config::Config;

fn cec_ctl() -> String {
    std::env::var("CEC_CTL").unwrap_or_else(|_| "cec-ctl".to_string())
}

/// Spawns `cmd`, enforces `timeout`, and returns the combined stdout+stderr on
/// failure. `label` is used for error context.
fn run_with_timeout(mut cmd: Command, timeout: Duration, label: &str) -> Result<(), String> {
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| format!("{label}: spawn: {e}"))?;

    let status = match child.wait_timeout(timeout) {
        Ok(Some(status)) => status,
        Ok(None) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("{label}: timed out after {}s", timeout.as_secs()));
        }
        Err(e) => return Err(format!("{label}: {e}")),
    };

    if status.success() {
        return Ok(());
    }

    let mut out = String::new();
    if let Some(mut s) = child.stdout.take() {
        let _ = s.read_to_string(&mut out);
    }
    if let Some(mut s) = child.stderr.take() {
        let _ = s.read_to_string(&mut out);
    }
    let code = status
        .code()
        .map(|c| c.to_string())
        .unwrap_or_else(|| "signal".to_string());
    Err(format!("{label}: exit {code}: {}", out.trim()))
}

pub fn run_cec(device: &str, args: &[&str]) -> Result<(), String> {
    let mut full = vec!["-d", device];
    full.extend_from_slice(args);
    let label = format!("{} {}", cec_ctl(), full.join(" "));
    let mut cmd = Command::new(cec_ctl());
    cmd.args(&full);
    run_with_timeout(cmd, Duration::from_secs(15), &label)
}

/// Configures the adapter as a playback device and claims a logical address. The
/// vc4 adapter loses this on reboot/replug, so the daemon (re)claims at startup
/// and again whenever a transmit fails.
pub fn claim(cfg: &Config) -> Result<(), String> {
    run_cec(&cfg.device, &["--playback", "--osd-name", &cfg.osd_name])
}

/// Runs an operator-supplied HDMI power command via `sh -c`, so the mechanism
/// (DRM/KMS modetest, wlr-randr, …) is the operator's choice and may use shell
/// features. `$SNAP` etc. expand from the daemon's environment.
pub fn run_shell(command: &str) -> Result<(), String> {
    let label = format!("`{command}`");
    let mut cmd = Command::new("sh");
    cmd.arg("-c").arg(command);
    run_with_timeout(cmd, Duration::from_secs(20), &label)
}
