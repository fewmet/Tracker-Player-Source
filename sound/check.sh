# Checks the sound engine. The folder needs in.f32 (48 kHz, stereo) and LabBand's own results of it, see labband/README.md.
# wsl -d Ubuntu -- bash -lc "bash /mnt/d/tracker-player-phone/sound/check.sh <folder>"
cd "$(dirname "$0")"; M=../apple/Core/Sources/Master; B=$(mktemp -d)
clang -O2 -Wall -Wextra -fsanitize=address,undefined -I$M/include -o $B/check check.c $M/master.c -lm 2> $B/said || { grep -v "Cannot export" $B/said; echo "FAIL it does not compile"; exit 1; }
grep -E "master.c|check.c" $B/said
ASAN_OPTIONS=detect_leaks=0 $B/check "$1" > $B/out; bad=$?; grep -vE "^PASS (style|bar)" $B/out; echo "$(grep -c "^PASS" $B/out) right"; exit $bad
