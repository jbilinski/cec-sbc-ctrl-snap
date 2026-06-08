#!/bin/sh
# hdmi-power on|off — cut/restore the Pi4 HDMI output via DRM/KMS DPMS.
#
# This is the default mechanism behind cec-sbc-ctrl's `hdmi-power` flag. It uses
# modetest (libdrm-tests) against the vc4 KMS driver, finds the first connected
# HDMI connector, and sets its DPMS property (0 = On, 3 = Off).
#
# IMPORTANT caveats (see README "HDMI port power"):
#   * vcgencmd display_power is a no-op under full KMS — DRM/KMS is required.
#   * Setting DPMS requires being DRM master. If a compositor (ubuntu-frame/Mir)
#     owns /dev/dri/card0, this fails with EACCES; drive power through the
#     compositor instead (e.g. wlr-randr on a wlroots compositor).
#   * As a one-shot, modetest applies the property and exits, which may not hold
#     the OFF state when nothing keeps DRM master. For a setup with no compositor
#     that needs a persistent OFF, hold DRM master open (kmsblank-style) instead.
set -eu

case "${1:-}" in
	on)  dpms=0 ;;
	off) dpms=3 ;;
	*)   echo "usage: hdmi-power on|off" >&2; exit 2 ;;
esac

conn=$(modetest -M vc4 -c 2>/dev/null | awk '/connected/ && /HDMI/ {print $1; exit}')
if [ -z "$conn" ]; then
	echo "hdmi-power: no connected HDMI connector found" >&2
	exit 1
fi

exec modetest -M vc4 -w "${conn}:DPMS:${dpms}"
