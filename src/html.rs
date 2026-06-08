//! Server-rendered web UI, generated in code so there is no template-engine
//! dependency.

use chrono::Local;

use crate::config::{Config, WEEKDAYS};
use crate::controller::StatusView;
use crate::schedule::desired_state;

/// Escapes text for safe interpolation into HTML element content or attribute
/// values (double-quoted).
fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

fn title(day: &str) -> String {
    let mut chars = day.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

pub fn render_index(cfg: &Config, status: &StatusView) -> String {
    let now = Local::now();
    let (control, on) = desired_state(cfg, now);
    let desired = if control {
        if on {
            "on"
        } else {
            "off"
        }
    } else {
        "uncontrolled"
    };

    let mut rows = String::new();
    for d in WEEKDAYS {
        let ds = match cfg.schedule.get(d) {
            Some(ds) => ds,
            None => continue,
        };
        let checked = if ds.enabled { " checked" } else { "" };
        rows.push_str(&format!(
            r#"        <tr>
          <td class="day">{title}</td>
          <td><input type="checkbox" name="{key}.enabled"{checked}></td>
          <td><input type="time" name="{key}.on" value="{on}" required></td>
          <td><input type="time" name="{key}.off" value="{off}" required></td>
        </tr>
"#,
            title = esc(&title(d)),
            key = esc(d),
            checked = checked,
            on = esc(&ds.on),
            off = esc(&ds.off),
        ));
    }

    let device_state = if status.device_present {
        r#"<span class="ok">(present)</span>"#
    } else {
        r#"<span class="err">(not found)</span>"#
    };

    let last_command_row = if status.last_command.is_empty() {
        String::new()
    } else {
        format!(
            "<dt>Last command</dt><dd>{}</dd>",
            esc(&status.last_command)
        )
    };
    let override_row = if status.override_until.is_empty() {
        String::new()
    } else {
        format!(
            "<dt>Manual override</dt><dd>until {}</dd>",
            esc(&status.override_until)
        )
    };
    let error_row = if status.last_error.is_empty() {
        String::new()
    } else {
        format!(
            r#"<dt>Last error</dt><dd class="err">{}</dd>"#,
            esc(&status.last_error)
        )
    };

    let hdmi_power_checked = if cfg.hdmi_power { " checked" } else { "" };

    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>CEC display control</title>
  <style>
    :root {{ color-scheme: light dark; }}
    body {{ font-family: system-ui, sans-serif; max-width: 640px; margin: 2rem auto; padding: 0 1rem; }}
    h1 {{ font-size: 1.4rem; }}
    table {{ border-collapse: collapse; width: 100%; margin: 1rem 0; }}
    th, td {{ text-align: left; padding: .4rem .5rem; border-bottom: 1px solid #8884; }}
    td.day {{ font-weight: 600; }}
    input[type=time] {{ font: inherit; }}
    .status {{ background: #8881; border-radius: 8px; padding: .75rem 1rem; margin: 1rem 0; font-size: .9rem; }}
    .status dt {{ font-weight: 600; }}
    .status dl {{ display: grid; grid-template-columns: max-content 1fr; gap: .25rem .75rem; margin: 0; }}
    .err {{ color: #c0392b; }}
    .ok {{ color: #2e7d32; }}
    .btnrow {{ display: flex; gap: .5rem; margin: 1rem 0; }}
    button {{ font: inherit; padding: .5rem 1rem; border-radius: 6px; border: 1px solid #8886; cursor: pointer; }}
    button.primary {{ font-weight: 600; }}
    fieldset {{ border: 1px solid #8884; border-radius: 8px; margin: 1rem 0; }}
    .adv label {{ display: inline-block; min-width: 9rem; }}
    .adv p {{ margin: .4rem 0; }}
  </style>
</head>
<body>
  <h1>CEC display control</h1>

  <div class="status">
    <dl>
      <dt>Now</dt><dd>{now}</dd>
      <dt>Scheduled state</dt><dd>{desired}</dd>
      <dt>Last applied</dt><dd>{last_applied}</dd>
      {last_command_row}
      <dt>CEC device</dt>
      <dd>{device} {device_state}</dd>
      {override_row}
      {error_row}
    </dl>
  </div>

  <div class="btnrow">
    <form method="post" action="/on"><button class="primary" type="submit">On now</button></form>
    <form method="post" action="/off"><button class="primary" type="submit">Off now</button></form>
  </div>
  <p style="font-size:.85rem;color:#888">Manual commands override the schedule until the next scheduled on/off time.</p>

  <form method="post" action="/schedule">
    <h2 style="font-size:1.1rem">Weekly schedule</h2>
    <table>
      <thead>
        <tr><th>Day</th><th>Enabled</th><th>Turn on</th><th>Turn off</th></tr>
      </thead>
      <tbody>
{rows}      </tbody>
    </table>
    <p style="font-size:.85rem;color:#888">A disabled day is left uncontrolled. If turn-off is at or before turn-on, the on window wraps past midnight.</p>

    <fieldset class="adv">
      <legend>Advanced</legend>
      <p><label for="reconcile-interval">Reconcile interval (s)</label>
        <input id="reconcile-interval" type="number" name="reconcile-interval" min="1" value="{interval}"></p>
      <p><label for="cec-device">CEC device</label>
        <input id="cec-device" type="text" name="cec-device" value="{device}"></p>
      <p><label for="cec-target">Target address</label>
        <input id="cec-target" type="text" name="cec-target" value="{target}"> <span style="color:#888">0 = TV</span></p>
      <p><label for="osd-name">OSD name</label>
        <input id="osd-name" type="text" name="osd-name" value="{osd_name}"></p>
    </fieldset>

    <fieldset class="adv">
      <legend>HDMI port power (Raspberry Pi)</legend>
      <p><label for="hdmi-power">Cycle HDMI port</label>
        <input id="hdmi-power" type="checkbox" name="hdmi-power"{hdmi_power_checked}>
        cut the HDMI signal after CEC off, restore it before CEC on</p>
      <p><label for="hdmi-off-delay">Off delay (s)</label>
        <input id="hdmi-off-delay" type="number" name="hdmi-off-delay" min="0" value="{hdmi_off_delay}">
        <span style="color:#888">after CEC standby, before cutting HDMI</span></p>
      <p><label for="hdmi-on-cmd">On command</label>
        <input id="hdmi-on-cmd" type="text" name="hdmi-on-cmd" value="{hdmi_on_cmd}" size="44"></p>
      <p><label for="hdmi-off-cmd">Off command</label>
        <input id="hdmi-off-cmd" type="text" name="hdmi-off-cmd" value="{hdmi_off_cmd}" size="44"></p>
      <p style="font-size:.85rem;color:#888">Commands run via <code>sh -c</code>. The default uses DRM/KMS
        (modetest). <code>vcgencmd display_power</code> is a no-op under full KMS. See the README for the
        wlr-randr alternative and the DRM-master/persistence caveat.</p>
    </fieldset>

    <button class="primary" type="submit">Save schedule</button>
  </form>
</body>
</html>
"#,
        now = esc(&now.format("%a %Y-%m-%d %H:%M:%S %Z").to_string()),
        desired = desired,
        last_applied = esc(&status.last_applied),
        last_command_row = last_command_row,
        device = esc(&cfg.device),
        device_state = device_state,
        override_row = override_row,
        error_row = error_row,
        rows = rows,
        interval = cfg.reconcile_interval.as_secs(),
        target = esc(&cfg.target),
        osd_name = esc(&cfg.osd_name),
        hdmi_power_checked = hdmi_power_checked,
        hdmi_off_delay = cfg.hdmi_off_delay.as_secs(),
        hdmi_on_cmd = esc(&cfg.hdmi_on_cmd),
        hdmi_off_cmd = esc(&cfg.hdmi_off_cmd),
    )
}
