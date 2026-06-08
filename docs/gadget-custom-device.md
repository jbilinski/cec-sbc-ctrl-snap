# Granting `/dev/cec0` to cec-sbc-ctrl under strict confinement

There is **no built-in snapd `cec` interface**, and `hardware-observe` only
grants read-only device access (CEC transmit needs write + ioctl). The supported
way to give a strictly-confined snap read-write-ioctl on `/dev/cec0` is the
**`custom-device`** interface, which is **gadget-only** and **does not
auto-connect** by default. You therefore need to own/rebuild the gadget snap.

## 1. Add the slot to the gadget snap

In the gadget snap's `snap/snapcraft.yaml`:

```yaml
slots:
  cec-dev:
    interface: custom-device
    custom-device: hdmi-cec        # must match the plug's custom-device value
    devices:
      - /dev/cec0                  # add /dev/cec1 too if the display is on HDMI1
    udev-tagging:
      - kernel: cec0
        subsystem: cec
```

`devices:` grants read-write-ioctl (`rwk`); use `read-devices:` only if you ever
want read-only. The `udev-tagging` block ensures the device gets the snap's
security tag when it appears (e.g. after HDMI hotplug or boot).

## 2. Auto-connect it at image build

Wire the app's plug to the gadget slot so no human has to run `snap connect`:

```yaml
connections:
  - plug: cec-sbc-ctrl:cec-dev
    slot: <gadget-name>:cec-dev    # replace <gadget-name> with your gadget's name
```

Rebuild the gadget and the Ubuntu Core image (or refresh the gadget on-device).

## 3. Verify on the device

```sh
snap connections cec-sbc-ctrl
# cec-dev  cec-sbc-ctrl:cec-dev  <gadget>:cec-dev  manual/gadget
```

If it shows `-` (unconnected), connect manually for a quick test:

```sh
sudo snap connect cec-sbc-ctrl:cec-dev <gadget>:cec-dev
```

## HDMI port power (`hdmi-power`) does NOT need a gadget change

The optional HDMI signal-cut feature uses DRM/KMS (`/dev/dri/card0`), which is
granted by the auto-connecting **`opengl`** plug already declared in the snap —
no gadget slot needed. Note that cutting the signal via DRM requires being DRM
master, so it only works if no compositor (`ubuntu-frame`/Mir) owns the output;
see the README "HDMI port power" caveats. Only `/dev/cec0` needs the
`custom-device` slot below.

## Notes

- `custom-device` is a super-privileged interface. For a **store-published**
  snap, Canonical store approval (a snap-declaration) is required both to let the
  gadget carry the slot and to allow auto-connection. For a **self-built image**
  you control, no store approval is needed.
- Confirm the gadget's `config.txt` uses full KMS (`dtoverlay=vc4-kms-v3d`); the
  kernel `/dev/cec0` API only exists under full KMS, not fake KMS
  (`vc4-fkms-v3d`).
- If you cannot modify the gadget, install cec-sbc-ctrl with `--devmode` instead
  (see the README).
