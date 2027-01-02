#!/usr/bin/env bash
# A 32-bit phone's start (.github/workflows/android-release.yml, after the 64-bit smoke test):
# installs the APK's armeabi-v7a libraries in an Android 11 emulator (its x86_64 google_apis image
# runs 32-bit ARM code) and starts the app. It must draw its first frame and still run after it:
# 0.6.1 ended in its first second on every 32-bit phone, and nothing had started it there (#3566).
#
#   tools/android/start-32bit.sh <apk> <out folder> [package]
#
# Needs adb with one emulator. The log and a screenshot go to the out folder.
set -euo pipefail

APK=$1
OUT=$2
PKG=${3:-com.misterdownloadmanager.android}
mkdir -p "$OUT"
. "$(dirname "$0")/device.sh"

fail() {
  echo "FAIL: $*" >&2
  adb logcat -d > "$OUT/start-32bit.txt" || true
  grep -E 'panicked|Fatal signal|Abort message|AndroidRuntime|start-up' "$OUT/start-32bit.txt" | tail -n 30 >&2 || true
  exit 1
}

adb shell getprop ro.product.cpu.abilist | grep -q armeabi-v7a || fail "this emulator runs no 32-bit ARM code"
adb uninstall "$PKG" > /dev/null 2>&1 || true
adb install --abi armeabi-v7a "$APK"
adb shell dumpsys package "$PKG" | grep -q 'primaryCpuAbi=armeabi-v7a' || fail "the 32-bit libraries weren't the ones installed"
adb logcat -c
adb shell am start -W -n "$PKG/com.misterdownloadmanager.android.MainActivity"

# Translated code is slow: up to two minutes for the first frame.
drawn=0
for _ in $(seq 60); do
  # Read whole, not piped into grep -q: that ends adb early, which pipefail counts as a failure.
  log=$(adb logcat -d -s mdm:I)
  case "$log" in *"start-up: first frame"*) drawn=1; break ;; esac
  sleep 2 # a pause between polls, under the bound above
done
[ "$drawn" = 1 ] || fail "no first frame on a 32-bit system in two minutes"
sleep 10 # still there once its background work has begun
adb shell pidof "$PKG" > /dev/null || fail "the app ended after its first frame on a 32-bit system"
adb exec-out screencap -p > "$OUT/start-32bit.png"
adb logcat -d > "$OUT/start-32bit.txt"
echo "32-bit start: the first frame drawn, and the app still runs"
