# cec-sbc-ctrl

A snap for **Ubuntu Core on a single-board computer** (developed/tested on a
**Raspberry Pi 4**) that powers an attached HDMI display on/off on a **per-weekday
schedule** via HDMI-CEC. Each day of the week has an enable toggle plus a turn-on
and a turn-off time. Set the schedule from a small web UI or with `snap set`.

It drives `cec-ctl` (from `v4l-utils`) against `/dev/cec0` — the kernel CEC API
exposed by the Pi4 `vc4_hdmi` driver under full KMS (`vc4-kms-v3d`, the Ubuntu
Core Pi gadget default).

## How it works

- snapd config is the source of truth. The web UI and `snap set` both write the
  same keys; the daemon re-reads them every reconcile interval.
- A **reconcile loop** (default every 60 s) computes the display's desired state
  for the current local time and transmits a CEC command only when it differs
  from the last applied state — so it recovers from a reboot mid-window without
  spamming the TV.
- **Manual On/Off** (UI buttons) overrides the schedule until the next scheduled
  transition.
- On startup, and after any transmit failure, the daemon claims a CEC logical
  address (`cec-ctl --playback`), which the vc4 adapter does not persist across
  reboot/replug.

## Ubuntu Core & Ubuntu Frame kiosks

This snap is built for **Ubuntu Core** appliance images and is meant to run
alongside an **Ubuntu Frame** kiosk. Ubuntu Frame (the Mir-based fullscreen
shell) draws the kiosk content; `cec-sbc-ctrl` independently powers the display
on/off on schedule. Install both — Frame for the UI, this snap as the daemon that
manages display power:

```sh
sudo snap install ubuntu-frame        # the kiosk shell (your kiosk app connects to it)
sudo snap install --dangerous cec-sbc-ctrl_0.1.0_arm64.snap
```

They do **not** contend over CEC: Frame/Mir drives the graphics pipeline
(DRM/KMS), while CEC is a separate kernel device (`/dev/cec0`). Two things to know
when pairing them:

- **Leave `hdmi-power` off with Ubuntu Frame.** Cutting the HDMI *signal* via
  DRM/KMS requires being **DRM master**, and Frame/Mir holds that on
  `/dev/dri/card0` — so the bundled `modetest` helper fails with `EACCES`. Frame
  is Mir-based (not wlroots), so the `wlr-randr` alternative doesn't apply either.
  With Frame, rely on **CEC standby/wake alone** (`hdmi-power=false`, the default),
  which puts the TV to sleep without touching the signal. Only use `hdmi-power` on
  a no-compositor setup (see "HDMI port power" below).
- **One owner of CEC.** Frame itself doesn't drive CEC, but if any other kiosk
  component does, the display state can flap. Let `cec-sbc-ctrl` be the only thing
  issuing CEC on that port.

## Supported single-board computers

The daemon itself is **hardware-agnostic**: it only shells out to `cec-ctl`
against `/dev/cecN` and reads its config from snapd. A board works when both are
true:

1. its kernel exposes a **CEC device** (`/dev/cec0`) for the connected HDMI
   output, and
2. you have an **Ubuntu Core image/gadget** for the board that grants that device
   to the snap via a `custom-device` slot (see
   [`docs/gadget-custom-device.md`](docs/gadget-custom-device.md)).

**Raspberry Pi 4 is the reference, tested target** (BCM2711, `vc4_hdmi` under full
KMS `vc4-kms-v3d`). The **Pi 400** and **Compute Module 4** are the same SoC and
behave identically. The **Pi 3B/3B+** also expose vc4 CEC under full KMS (slower,
but fine for a static kiosk). The **Pi 5** (BCM2712) exposes CEC through a
different HDMI block — it should work for CEC, but is untested here and the
`hdmi-power` DRM default would need its DRM driver name rather than `vc4`.

Other popular SBCs whose mainline HDMI drivers expose kernel CEC (so the
`cec-ctl` path should work *where an Ubuntu Core image exists for the board*):

| SoC family | HDMI/CEC driver | Example boards |
|---|---|---|
| Rockchip RK3399 | `dw-hdmi` / `dw-hdmi-cec` | Radxa Rock Pi 4, NanoPC-T4 |
| Rockchip RK3588(S) | `dw-hdmi-qp` / `dw-hdmi-cec` | Radxa Rock 5B, Orange Pi 5 |
| Amlogic S905/S922X | `meson-dw-hdmi` / `dw-hdmi-cec` | Odroid C4, Odroid N2+, Khadas VIM3, Libre Computer Le Potato |

Caveats for non-Pi boards (verify on the device before relying on it):

- **`hdmi-power` is Pi-specific by default.** The bundled `hdmi-power.sh` calls
  `modetest -M vc4`. On other SoCs set `hdmi-on-cmd`/`hdmi-off-cmd` to the right
  DRM driver (e.g. `-M rockchip`, `-M meson`) — or just use CEC-only.
- **Device path** may be `/dev/cec0` or `/dev/cec1` depending on the port/driver;
  set `cec-device` accordingly.
- Confirm CEC works first: `ls /dev/cec*` and `cec-ctl -d /dev/cec0 -S` on the
  board. These boards are community/vendor Ubuntu Core targets, not
  Canonical-reference like the Pi.

## Configuration

| key                         | default     | meaning                                  |
|-----------------------------|-------------|------------------------------------------|
| `schedule.<day>.enabled`    | weekdays on | `<day>` = `monday`..`sunday`             |
| `schedule.<day>.on`         | `08:00`     | turn-on time, `HH:MM` local              |
| `schedule.<day>.off`        | `18:00`     | turn-off time, `HH:MM` local             |
| `reconcile-interval`        | `60`        | seconds between reconcile ticks          |
| `cec-device`                | `/dev/cec0` | CEC device (HDMI1 may be `/dev/cec1`)    |
| `cec-target`                | `0`         | display's CEC logical address (0 = TV)   |
| `osd-name`                  | `kiosk`     | OSD name claimed by the Pi               |
| `port`                      | `8088`      | web UI port                              |
| `web-ui`                    | `true`      | serve the web UI; `false` = schedule-only, no open socket (see below) |
| `hdmi-power`                | `false`     | also cut/restore the HDMI signal (see below) |
| `hdmi-off-delay`            | `5`         | seconds after CEC standby before cutting HDMI |
| `hdmi-on-cmd`               | DRM helper  | command (via `sh -c`) to power HDMI on   |
| `hdmi-off-cmd`              | DRM helper  | command (via `sh -c`) to power HDMI off  |

A **disabled** day is left uncontrolled. If turn-off is at or before turn-on, the
on window wraps past midnight.

```sh
sudo snap set cec-sbc-ctrl schedule.monday.on=07:30 schedule.monday.off=19:00
sudo snap set cec-sbc-ctrl reconcile-interval=30 cec-device=/dev/cec0 cec-target=0
```

Web UI: `http://<pi-ip>:8088`.

> Schedule times use the Pi's local time. Confirm the timezone is correct
> (`timedatectl` on Ubuntu Core).

### Disabling the web UI

The UI has **no authentication** — anyone who can reach the port can change the
schedule or toggle the display. On an untrusted network, or any deployment that's
configured only via `snap set`, turn it off:

```sh
sudo snap set cec-sbc-ctrl web-ui=false
sudo snap restart cec-sbc-ctrl        # web-ui is read at startup
```

With `web-ui=false` the daemon **never opens a listening socket** (no port bound
at all — not just an empty page), and runs schedule-only. Everything stays fully
controllable from the CLI, including manual on/off:

```sh
sudo snap set cec-sbc-ctrl schedule.monday.on=07:30 schedule.monday.off=18:00
sudo snap set cec-sbc-ctrl web-ui=true     # re-enable, then restart
```

Re-enabling likewise takes effect on the next `snap restart cec-sbc-ctrl`. To keep
the UI but limit exposure instead of disabling it, firewall the port or front it
with an authenticated reverse proxy — the daemon serves plain HTTP with no auth.

> Note: there is no UI button to disable the UI (that would be a lock-yourself-out
> foot-gun); `web-ui` is a deliberate CLI/`snap set`-only switch. Saving the
> schedule form never changes it.

## HDMI port power (Raspberry Pi)

Some displays don't fully sleep on CEC standby alone, or show "no signal" noise.
Set `hdmi-power=true` to also cut the HDMI **signal** around the CEC commands:

- **Off:** send CEC standby → wait `hdmi-off-delay` seconds → run `hdmi-off-cmd`.
- **On:** run `hdmi-on-cmd` (restores signal/HPD first) → send CEC image-view-on.

```sh
sudo snap set cec-sbc-ctrl hdmi-power=true hdmi-off-delay=5
```

The commands run via `sh -c`, so you choose the mechanism. The bundled default is
`$SNAP/bin/hdmi-power on|off`, which uses **DRM/KMS DPMS** (`modetest -M vc4`) —
the only thing that actually cuts the signal on a Pi4 under full KMS.

### Important caveats (read before enabling)

- **`vcgencmd display_power` does NOT work under full KMS** (Ubuntu Core's
  default). It returns success but the signal stays on, because the kernel
  (DRM/KMS), not the firmware, owns the display. Don't use it.
- **Only one process can be DRM master.** If a compositor (`ubuntu-frame`/Mir)
  owns `/dev/dri/card0`, the DRM/KMS default fails with `EACCES`. In that case
  drive power **through the compositor** — e.g. on a wlroots compositor:
  ```sh
  sudo snap set cec-sbc-ctrl \
    hdmi-on-cmd='wlr-randr --output HDMI-A-1 --on' \
    hdmi-off-cmd='wlr-randr --output HDMI-A-1 --off'
  ```
  (requires the `wlr-randr` binary and Wayland access; stock ubuntu-frame/Mir
  exposes no such knob.)
- **Persistence:** as a one-shot, `modetest` applies DPMS and exits; with nothing
  holding DRM master the OFF state may revert. For a no-compositor setup needing a
  persistent OFF, hold DRM master open (kmsblank-style) instead of the one-shot
  helper. `wlr-randr` through a compositor persists because the compositor stays
  master.
- The on-first / off-after ordering means CEC is never used while HDMI is down, so
  it sidesteps `CEC_CAP_NEEDS_HPD` issues. If you bypass that ordering, verify the
  flag with `cec-ctl --help-all` / topology on real hardware.

The DRM/KMS default needs `/dev/dri/card0`, granted by the auto-connecting
`opengl` plug — no gadget change required for HDMI power (CEC still needs the
gadget `custom-device` slot).

## Build

```sh
cargo build --release   # local compile check on a dev box (needs the Rust toolchain)
snapcraft               # build the .snap (build on arm64, on the Pi, or via remote-build)
```

The snap builds with the `rust` plugin (stable channel). `cec-ctl` and `modetest`
are staged from the `v4l-utils` and `libdrm-tests` Ubuntu packages.

### Build the .snap in CI (GitHub Actions)

[`.github/workflows/build-snap.yml`](.github/workflows/build-snap.yml) builds the
artifact on every push/PR and on `v*` tags:

1. **check** (x86) — `cargo fmt --check`, `cargo clippy -D warnings`, `cargo build`
   for fast compile/lint feedback.
2. **build-snap** — builds the **arm64** `.snap` natively on a GitHub-hosted
   `ubuntu-22.04-arm` runner (via `snapcore/action-build`) and uploads it as the
   `cec-sbc-ctrl-arm64-snap` workflow artifact. Native arm64 avoids cross-compiling
   both the Rust binary and the arm64 stage-packages.
3. **release** — on a `v*` tag, attaches the `.snap` to the GitHub Release.

Download the artifact from the run's **Summary → Artifacts** (or the Release
assets for a tag), then install it with the devmode/strict steps below.

> **Runner note:** GitHub's `ubuntu-22.04-arm` runners are free for **public**
> repositories. For a **private** repo, either enable arm64 *larger runners*
> (paid), or build locally/off-CI with `snapcraft remote-build` (which compiles on
> Launchpad's arm64 builders) — then attach the resulting `.snap` to a release by
> hand.

## Install

### Devmode (no gadget changes — quickest for testing)

```sh
sudo snap install --devmode --dangerous cec-sbc-ctrl_0.1.0_arm64.snap
```

Under devmode, AppArmor is non-enforcing so `cec-ctl` reaches `/dev/cec0`
directly. The web UI works regardless of CEC access.

### Strict (production)

Strict confinement needs `/dev/cec0` granted by a `custom-device` slot in your
**gadget snap** — there is no built-in `cec` interface. See
[`docs/gadget-custom-device.md`](docs/gadget-custom-device.md). After the gadget
provides and connects the slot:

```sh
sudo snap install --dangerous cec-sbc-ctrl_0.1.0_arm64.snap
snap connections cec-sbc-ctrl    # cec-dev should show connected to the gadget slot
```

## Troubleshooting

- `ls /dev/cec*` — if absent, the gadget isn't using full KMS, or nothing is
  plugged into HDMI. CEC needs `vc4-kms-v3d`.
- `snap logs -f cec-sbc-ctrl` — startup claim, reconcile ticks, CEC errors.
- `cec-ctl -d /dev/cec0 -S` — scan the CEC topology to confirm the TV responds.
- If a kiosk compositor (`ubuntu-frame`/Mir) also touches CEC on the same port,
  watch for the display state flapping; only one component should manage CEC.

See [`docs/provisioning.md`](docs/provisioning.md) for the full device runbook.
