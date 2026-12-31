# Packs the sound engine for the site: wsl -d Ubuntu -- bash -lc "bash /mnt/d/tracker-player-phone/sound/wasm.sh /mnt/d/tracker-player-site"
# In a script and not as a file of its own, because the Windows and Mac apps keep only scripts and styles for use without a connection.
set -e
cd "$(dirname "$0")/../apple/Core/Sources/Master"; T=$(mktemp -d)
clang --target=wasm32 -O2 -ffp-contract=off -fno-builtin-memset -fno-builtin-memcpy -nostdlib -Iinclude -Wl,--no-entry -Wl,--allow-undefined -Wl,-s \
  $(for f in tp_size tp_start tp_set tp_song tp_run tp_look; do echo "-Wl,--export=$f"; done) -Wl,--export=__heap_base -o "$T/m.wasm" master.c
{ echo '/* The sound engine as WebAssembly, made by sound/wasm.sh from master.c: LabBand'"'"'s mastering (https://github.com/Blueturboguy07/labband) with an equalizer.'
  echo '   SPDX-License-Identifier: AGPL-3.0-or-later */'; echo "window.TRACKER_SOUND_ENGINE = \"$(base64 -w0 "$T/m.wasm")\";"; } > "$1/sound-engine.js"
stat -c '%s bytes' "$T/m.wasm" "$1/sound-engine.js"
