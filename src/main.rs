//! cec-sbc-ctrl is a daemon for Ubuntu Core on a single-board computer (e.g. a
//! Raspberry Pi 4) that turns an attached HDMI display on/off on a per-weekday
//! schedule via HDMI-CEC (`cec-ctl`).
//!
//! Configuration lives in snapd config (source of truth) and is read with
//! `snapctl get`; it is editable either with `snap set cec-sbc-ctrl ...` or via
//! the web UI (which writes back with `snapctl set`). A reconcile loop re-reads
//! the config every interval, computes the display's desired power state for the
//! current local time, and only transmits a CEC command when it differs from the
//! last applied state. Manual On/Off from the UI overrides the schedule until the
//! next scheduled transition.

mod cec;
mod config;
mod controller;
mod html;
mod schedule;

use std::sync::Arc;
use std::thread;

use tiny_http::{Header, Method, Request, Response, Server};

use config::{load_config, valid_hhmm, WEEKDAYS};
use controller::Controller;

fn main() {
    let controller = Arc::new(Controller::new());
    let cfg = load_config();

    // Claim a logical address up front; tolerate a missing/unconfigured device
    // (e.g. nothing plugged in yet) — the reconcile loop will keep trying.
    if let Err(e) = cec::claim(&cfg) {
        eprintln!("cec: initial claim failed (will retry on demand): {e}");
    }

    // Reconcile loop: re-read config each tick so `snap set` / UI edits take
    // effect, including a changed reconcile interval.
    {
        let controller = Arc::clone(&controller);
        thread::spawn(move || loop {
            let cfg = load_config();
            controller.reconcile(&cfg);
            thread::sleep(cfg.reconcile_interval);
        });
    }

    // When the web UI is disabled, never open a listening socket — run
    // schedule-only and let snapd config (`snap set`) be the sole control plane.
    // The reconcile loop above keeps running; park the main thread so the
    // process (and that loop) stay alive.
    if !cfg.web_ui {
        println!(
            "cec-sbc-ctrl: web UI disabled (web-ui=false); schedule-only mode (device: {}, interval: {}s)",
            cfg.device,
            cfg.reconcile_interval.as_secs()
        );
        loop {
            thread::sleep(std::time::Duration::from_secs(3600));
        }
    }

    let addr = format!("0.0.0.0:{}", cfg.port);
    let server = match Server::http(&addr) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("cec-sbc-ctrl: failed to bind {addr}: {e}");
            std::process::exit(1);
        }
    };
    println!(
        "cec-sbc-ctrl listening on :{}  (device: {}, interval: {}s)",
        cfg.port,
        cfg.device,
        cfg.reconcile_interval.as_secs()
    );

    for request in server.incoming_requests() {
        let controller = Arc::clone(&controller);
        thread::spawn(move || handle(request, &controller));
    }
}

fn handle(request: Request, controller: &Controller) {
    let method = request.method().clone();
    // Strip any query string; the daemon has no query params.
    let path = request.url().split('?').next().unwrap_or("/").to_string();

    match (method, path.as_str()) {
        (Method::Get, "/") => {
            let cfg = load_config();
            let body = html::render_index(&cfg, &controller.snapshot());
            let header =
                Header::from_bytes(&b"Content-Type"[..], &b"text/html; charset=utf-8"[..]).unwrap();
            let _ = request.respond(Response::from_string(body).with_header(header));
        }
        (Method::Get, "/healthz") => {
            let _ = request.respond(Response::from_string("ok\n"));
        }
        (Method::Post, "/schedule") => handle_schedule(request),
        (Method::Post, "/on") => handle_manual(request, controller, true),
        (Method::Post, "/off") => handle_manual(request, controller, false),
        (Method::Get, _) => {
            let _ = request.respond(Response::from_string("not found\n").with_status_code(404u16));
        }
        _ => {
            let _ = request
                .respond(Response::from_string("method not allowed\n").with_status_code(405u16));
        }
    }
}

fn redirect_home(request: Request) {
    let header = Header::from_bytes(&b"Location"[..], &b"/"[..]).unwrap();
    let _ = request.respond(Response::empty(303u16).with_header(header));
}

fn bad_request(request: Request, msg: &str) {
    let _ = request.respond(Response::from_string(msg).with_status_code(400u16));
}

fn handle_manual(mut request: Request, controller: &Controller, on: bool) {
    // Drain the (empty) body before responding so the connection stays sane.
    let _ = read_body(&mut request);
    let cfg = load_config();
    match controller.manual(&cfg, on) {
        Ok(()) => redirect_home(request),
        Err(e) => {
            let _ = request.respond(Response::from_string(e).with_status_code(502u16));
        }
    }
}

fn handle_schedule(mut request: Request) {
    let body = match read_body(&mut request) {
        Ok(b) => b,
        Err(e) => return bad_request(request, &e),
    };
    let form = parse_form(&body);

    let mut args: Vec<String> = Vec::new();
    for d in WEEKDAYS {
        let enabled = form_has(&form, &format!("{d}.enabled"));
        let on = form_get(&form, &format!("{d}.on"));
        let off = form_get(&form, &format!("{d}.off"));
        if !valid_hhmm(&on) || !valid_hhmm(&off) {
            return bad_request(request, &format!("invalid time for {d} (use HH:MM)"));
        }
        args.push(format!("schedule.{d}.enabled={enabled}"));
        args.push(format!("schedule.{d}.on={on}"));
        args.push(format!("schedule.{d}.off={off}"));
    }

    let interval = form_get(&form, "reconcile-interval");
    if !interval.is_empty() {
        match interval.parse::<u64>() {
            Ok(n) if n > 0 => args.push(format!("reconcile-interval={interval}")),
            _ => return bad_request(request, "reconcile-interval must be a positive integer"),
        }
    }
    for key in ["cec-device", "cec-target", "osd-name"] {
        let v = form_get(&form, key);
        if !v.is_empty() {
            args.push(format!("{key}={v}"));
        }
    }

    args.push(format!("hdmi-power={}", form_has(&form, "hdmi-power")));
    let off_delay = form_get(&form, "hdmi-off-delay");
    if !off_delay.is_empty() {
        match off_delay.parse::<u64>() {
            Ok(_) => args.push(format!("hdmi-off-delay={off_delay}")),
            Err(_) => return bad_request(request, "hdmi-off-delay must be a non-negative integer"),
        }
    }
    for key in ["hdmi-on-cmd", "hdmi-off-cmd"] {
        let v = form_get(&form, key);
        if !v.is_empty() {
            args.push(format!("{key}={v}"));
        }
    }

    match std::process::Command::new("snapctl")
        .arg("set")
        .args(&args)
        .output()
    {
        Ok(out) if out.status.success() => redirect_home(request),
        Ok(out) => {
            let msg = format!(
                "snapctl set failed: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            );
            let _ = request.respond(Response::from_string(msg).with_status_code(500u16));
        }
        Err(e) => {
            let _ = request.respond(
                Response::from_string(format!("snapctl set: {e}")).with_status_code(500u16),
            );
        }
    }
}

fn read_body(request: &mut Request) -> Result<String, String> {
    let mut body = String::new();
    request
        .as_reader()
        .read_to_string(&mut body)
        .map_err(|e| e.to_string())?;
    Ok(body)
}

// --- application/x-www-form-urlencoded parsing -------------------------------

fn parse_form(body: &str) -> Vec<(String, String)> {
    body.split('&')
        .filter(|p| !p.is_empty())
        .map(|pair| {
            let mut it = pair.splitn(2, '=');
            let k = percent_decode(it.next().unwrap_or(""));
            let v = percent_decode(it.next().unwrap_or(""));
            (k, v)
        })
        .collect()
}

fn form_get(form: &[(String, String)], key: &str) -> String {
    form.iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.clone())
        .unwrap_or_default()
}

fn form_has(form: &[(String, String)], key: &str) -> bool {
    form.iter().any(|(k, _)| k == key)
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                let hi = hex_val(bytes[i + 1]);
                let lo = hex_val(bytes[i + 2]);
                match (hi, lo) {
                    (Some(h), Some(l)) => {
                        out.push(h << 4 | l);
                        i += 3;
                    }
                    _ => {
                        out.push(b'%');
                        i += 1;
                    }
                }
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}
