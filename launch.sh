#!/bin/sh
# Launch wrapper: put the staged v4l-utils binaries on PATH and point the daemon
# at the bundled cec-ctl, then exec it. The daemon reads its own configuration
# directly from snapctl, so no config translation happens here.
set -eu

export PATH="$SNAP/usr/bin:$PATH"
export CEC_CTL="$SNAP/usr/bin/cec-ctl"
# Staged v4l-utils shared libs (arm64 on Pi4; the generic dir covers others).
export LD_LIBRARY_PATH="$SNAP/usr/lib:$SNAP/usr/lib/aarch64-linux-gnu:${LD_LIBRARY_PATH:-}"

exec "$SNAP/bin/cec-sbc-ctrl"
