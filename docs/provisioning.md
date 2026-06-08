# cec-sbc-ctrl device runbook

Provisioning a Raspberry Pi 4 / Ubuntu Core kiosk to power its HDMI display on a
weekly schedule.

## Prerequisites

- Raspberry Pi 4 running Ubuntu Core 22, display connected via HDMI.
- Gadget uses full KMS (`vc4-kms-v3d`) — the default Pi gadget. Confirm:
  ```sh
  ls /dev/cec*        # expect /dev/cec0 (HDMI0); /dev/cec1 if using HDMI1
  ```
  If `/dev/cec0` is missing: nothing is plugged into HDMI, or the gadget isn't on
  full KMS.
- Pi timezone is correct (schedules use local time):
  ```sh
  timedatectl
  sudo timedatectl set-timezone America/Los_Angeles   # example
  ```

## Install

### Option A — devmode (fastest, no gadget changes)

```sh
sudo snap install --devmode --dangerous cec-sbc-ctrl_0.1.0_arm64.snap
```

### Option B — strict (production)

1. Add and connect the `custom-device` slot in the gadget — see
   [`gadget-custom-device.md`](gadget-custom-device.md).
2. Install:
   ```sh
   sudo snap install --dangerous cec-sbc-ctrl_0.1.0_arm64.snap
   snap connections cec-sbc-ctrl     # cec-dev connected to the gadget slot
   ```

## Configure the schedule

Web UI (from any machine on the network):

```
http://<pi-ip>:8088
```

Set per-day enable + on/off times, Save. Or via CLI:

```sh
sudo snap set cec-sbc-ctrl \
  schedule.monday.enabled=true schedule.monday.on=07:30 schedule.monday.off=19:00 \
  schedule.saturday.enabled=false schedule.sunday.enabled=false
sudo snap set cec-sbc-ctrl reconcile-interval=60 cec-device=/dev/cec0 cec-target=0
```

Optional — also cut the HDMI signal around CEC (see README "HDMI port power" for
the DRM-master/compositor and persistence caveats; `vcgencmd display_power` is a
no-op under full KMS):

```sh
sudo snap set cec-sbc-ctrl hdmi-power=true hdmi-off-delay=5
# verify the default DRM helper can find the connector and isn't blocked by a compositor:
modetest -M vc4 -c | awk '/connected/ && /HDMI/'
$SNAP/bin/hdmi-power off   # (run as: /snap/cec-sbc-ctrl/current/bin/hdmi-power off)
```

## Verify

```sh
snap logs -f cec-sbc-ctrl             # startup claim, reconcile ticks, errors
cec-ctl -d /dev/cec0 -S               # topology scan; the TV should respond
```

- In the web UI, click **On now** / **Off now** — the display should power on /
  go to standby within a few seconds.
- Set a window starting a minute or two ahead and confirm the reconcile loop
  toggles the display at the boundary.
- Reboot mid-window and confirm the display returns to the scheduled state on the
  next reconcile tick.

## Known gotchas

- **Logical address not persistent.** The vc4 adapter loses its claimed address
  on reboot/replug; the daemon re-claims at startup and after any transmit
  failure, so this is handled — but if you run `cec-ctl` by hand first run
  `cec-ctl -d /dev/cec0 --playback`.
- **Compositor contention.** If `ubuntu-frame`/Mir is also driving CEC on the same
  HDMI port, the display state can flap. Decide which component owns CEC.
- **Wrong HDMI port.** If the display is on HDMI1, set `cec-device=/dev/cec1` and
  list `/dev/cec1` in the gadget slot.
