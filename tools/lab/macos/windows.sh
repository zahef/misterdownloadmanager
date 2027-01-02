# MDM's windows on macOS, checked with real clicks (area issue #2735): sourced by verify.sh, with
# the lab server running. A menu opened at the window's bottom stays on the screen; an open menu
# goes when another app comes in front, and one opened then stays; dialogs stay above the main
# window; a drawn title bar has its buttons on the left in Aqua, and they work; the window moves
# by it and resizes from its corner; a minimized window comes back. Pictures: <out>/windows-*.png.

# MDM's menus on the screen (windows of its own at the floating level): "x y w h" a line.
wn_menus() { mt windows "$PID" | awk -F'\t' '$3 == 3 {print $4, $5, $6, $7}'; }
wn_is() { # <what was found> <what should be> <text>
  if [ "$1" = "$2" ]; then check PASS "windows: $3"; else check FAIL "windows: $3 (found: '$1', not '$2')"; fi
}
# Which of two of MDM's windows is in front ("mt windows" lists them front to back).
wn_front() { mt windows "$PID" | awk -F'\t' -v a="$1" -v b="$2" '$1 == a {print "first"; exit} $1 == b {print "second"; exit}'; }
wn_front_app() { mt activate "$PID" >/dev/null; sleep 1; }

# How many windows MDM has on the screen at any level (a menu, and mini mode, is one more), and
# their ids.
wn_count() { mt windows "$PID" | wc -l | tr -d ' '; }
wn_ids() { mt windows "$PID" | cut -f1 | sort; }
# The main window went into the Dock. A crash leaves no window either: MDM must still run.
wn_minimized() { # <text>
  if kill -0 "$PID" 2>/dev/null; then
    wn_is "$(bounds "$MAIN")" "" "$1"
  else
    check FAIL "windows: $1 (MDM ended)"
  fi
}

# A menu opened while another app is in front stays open, over the main window and over mini mode.
wn_menus_elsewhere() {
  local x y w h n before mini
  read -r x y w h < <(bounds "$MAIN")
  park; sleep 1; n=$(wn_count)
  mt activate "$(pgrep -x Finder | head -1)" >/dev/null; sleep 1.5
  mt click "$((x + w / 2))" "$((y + h - 160))" right; sleep 2.5
  screen "$OUT/windows-menu-elsewhere.png"
  wn_is "$(wn_count)" "$((n + 1))" "a right click with another app in front opens a menu that stays"
  park; wn_front_app; mt key 53; sleep 1
  wn_is "$(wn_count)" "$n" "Esc closed it"

  before=$(wn_ids)
  mdm /show mini-mode; sleep 2.5
  mini=$(comm -13 <(echo "$before") <(wn_ids) | tail -1)
  if [ -z "$mini" ]; then check FAIL "windows: mini mode opened"; return; fi
  read -r x y w h < <(bounds "$mini")
  park; sleep 1; n=$(wn_count)
  mt activate "$(pgrep -x Finder | head -1)" >/dev/null; sleep 1.5
  mt click "$((x + w / 2))" "$((y + 70))" right; sleep 2.5
  screen "$OUT/windows-menu-mini.png"
  wn_is "$(wn_count)" "$((n + 1))" "a right click in mini mode with another app in front opens a menu that stays"
  park; wn_front_app; mt key 53; sleep 1
  # Closed by a click on its Close button, at the end of its head, after one that closes a menu
  # still open.
  [ "$(wn_count)" = "$n" ] || { mt click "$((x + 60))" "$((y + 16))"; sleep 1; }
  mt click "$((x + w - 20))" "$((y + 16))"; sleep 1.5
  wn_is "$(bounds "$mini")" "" "mini mode closed"
}

wn_menus_check() {
  local x y w h l t r b wx wy ww wh other
  read -r x y w h < <(bounds "$MAIN")
  read -r wx wy ww wh < <(mt work)
  log "main window $x,$y ${w}x$h; the screen's work area $wx,$wy ${ww}x$wh"
  wn_front_app
  # A right click near the list's bottom: the whole menu inside the screen's work area.
  mt click "$((x + w / 2))" "$((y + h - 75))" right; sleep 1.5
  screen "$OUT/windows-menu-bottom.png"
  read -r l t r b < <(wn_menus | head -1)
  if [ -z "${b:-}" ]; then
    check FAIL "windows: a right click near the bottom opened a menu"
  elif [ "$((t + b))" -le "$((wy + wh))" ] && [ "$t" -ge "$wy" ]; then
    check PASS "windows: the menu opened near the bottom is all on the screen ($t to $((t + b)), the screen to $((wy + wh)))"
  else
    check FAIL "windows: the menu opened near the bottom leaves the screen ($t to $((t + b)), the screen to $((wy + wh)))"
  fi
  mt key 53; sleep 1

  # The Downloads menu, opened with a click on its title, then another app in front: first
  # Finder, beside MDM's window, then an app whose window covers it.
  for other in Finder covering Cmd+Tab; do
    wn_front_app
    mt click "$((x + 110))" "$((y + 28 + 10))"; park; sleep 1.5
    wn_is "$(wn_menus | wc -l | tr -d ' ')" 1 "the Downloads menu opened (before $other)"
    case $other in
      Finder) mt activate "$(pgrep -x Finder | head -1)" >/dev/null ;;
      covering) mt cover 6 & ;;
      Cmd+Tab) mt key 48 cmd ;;
    esac
    sleep 3
    screen "$OUT/windows-menu-$other.png"
    wn_is "$(wn_menus | wc -l | tr -d ' ')" 0 "the menu went when another app came in front ($other)"
    sleep 4
    wn_front_app
    [ -n "$(wn_menus)" ] && { mt key 53; sleep 1; }
  done
}

wn_dialog_check() {
  local about x y w h
  wn_front_app
  about=$(opened mdm /show about) || { check FAIL "windows: About opened"; return; }
  sleep 2
  read -r x y w h < <(bounds "$MAIN")
  # The main window's status bar, away from the dialog in its middle.
  mt click "$((x + 60))" "$((y + h - 12))"; sleep 1.5
  screen "$OUT/windows-dialog.png"
  mt windows "$PID" >"$OUT/windows-dialog.txt"
  wn_is "$(wn_front "$about" "$MAIN")" first "a dialog stays above the main window when that is clicked"
  # Again and again, then the button held down, then macOS's own title bar soon after a click in
  # the window (the pointer still from then on).
  for _ in 1 2 3 4 5; do mt click "$((x + 60))" "$((y + h - 12))"; sleep 1; done
  sleep 0.5
  wn_is "$(wn_front "$about" "$MAIN")" first "it is still above it after five more clicks"
  mt press "$((x + 60))" "$((y + h - 12))" 2; sleep 1.5
  wn_is "$(wn_front "$about" "$MAIN")" first "it is still above it after the button was held for 2 s"
  mt click "$((x + 60))" "$((y + h - 12))"; sleep 0.4
  mt click "$((x + w - 60))" "$((y + 14))"; sleep 2
  wn_is "$(wn_front "$about" "$MAIN")" first "it is still above it after a click on macOS's title bar"
  # The main window has the keys: Cmd+N opens Add URL from it.
  local add
  if add=$(opened mt key 45 cmd); then
    check PASS "windows: the clicked main window takes the keys with a dialog above it"
    mt click "$(bounds "$add" | awk '{print $1 + $3 / 2}')" "$(bounds "$add" | awk '{print $2 + 12}')"; sleep 0.5; mt key 53; sleep 1
  else
    check FAIL "windows: the clicked main window takes the keys with a dialog above it"
  fi
  # Another app in front, then MDM's main window clicked: the dialog comes with it.
  mt cover 3 & sleep 5
  wn_front_app
  wn_is "$(wn_front "$about" "$MAIN")" first "it is still above it after another app was in front"
  mt click "$(bounds "$about" | awk '{print $1 + $3 / 2}')" "$(bounds "$about" | awk '{print $2 + 12}')"; sleep 0.5; mt key 53; sleep 1
  wn_is "$(bounds "$about")" "" "Esc closed the dialog"
}

wn_title_bars() {
  local t x y w h x2 y2 w2 h2
  for t in luna metro aqua; do
    mdm /show "theme:$t"; sleep 2.5; wn_front_app; park; sleep 0.5
    shoot "$MAIN" "$OUT/windows-$t.png"
  done
  # Aqua is on: the buttons from the left are Close, Minimize, Maximize, 23 points each, 8 in.
  read -r x y w h < <(bounds "$MAIN")
  mt click "$((x + 65))" "$((y + 16))"; sleep 2.5
  read -r x2 y2 w2 h2 < <(bounds "$MAIN")
  if [ "${w2:-0}" -gt "$w" ]; then
    check PASS "windows: aqua's third button from the left zoomed the window (${w}x$h, then ${w2}x$h2)"
    mt click "$((x2 + 65))" "$((y2 + 16))"; sleep 2.5
  else
    check FAIL "windows: aqua's third button from the left zoomed the window (${w}x$h, then ${w2:-?}x${h2:-?})"
  fi
  read -r x2 y2 w2 h2 < <(bounds "$MAIN")
  wn_is "${w2:-?}x${h2:-?}" "${w}x$h" "and it is back at its size"
  # Resized from its bottom right corner by AppKit.
  if [ -n "${h2:-}" ]; then
    mt drag "$((x2 + w2 - 1))" "$((y2 + h2 - 1))" "$((x2 + w2 - 81))" "$((y2 + h2 - 61))"; sleep 1.5
    read -r x y w h < <(bounds "$MAIN")
    if [ "$((w2 - w))" -ge 60 ] && [ "$((h2 - h))" -ge 40 ]; then
      check PASS "windows: the window resizes from its corner (${w2}x$h2, then ${w}x$h)"
    else
      check FAIL "windows: the window resizes from its corner (${w2}x$h2, then ${w}x$h)"
    fi
    # Moved by its bar, down: on a small screen the window is right under the menu bar.
    mt drag "$((x + w / 2))" "$((y + 16))" "$((x + w / 2 + 40))" "$((y + 56))"; sleep 1.5
    read -r x2 y2 w2 h2 < <(bounds "$MAIN")
    # A drag begins some points after the press.
    if [ "$((x2 - x))" -ge 20 ] && [ "$((y2 - y))" -ge 15 ] && [ "${w2}x$h2" = "${w}x$h" ]; then
      check PASS "windows: the window moves by its bar ($((x2 - x)),$((y2 - y)))"
    else
      check FAIL "windows: the window moves by its bar ($((x2 - x)),$((y2 - y)) ${w2}x$h2, was ${w}x$h)"
    fi
  fi
  # macOS's own bar back, and the drawn one again: the same outline.
  mdm /show theme:classic; sleep 2.5
  read -r x y w h < <(bounds "$MAIN")
  mdm /show theme:aqua; sleep 2.5
  read -r x2 y2 w2 h2 < <(bounds "$MAIN")
  log "classic: $x,$y ${w}x$h; aqua again: $x2,$y2 ${w2}x$h2"
  wn_is "$x2,$y2" "$x,$y" "the window stays in its place from macOS's title bar to a drawn one"
  # Minimize, the second from the left.
  mt click "$((x2 + 42))" "$((y2 + 16))"; sleep 2.5
  wn_minimized "aqua's second button from the left minimized the window"
  # And brought back: by MDM started again, by its icon in the Dock, and with macOS's own bar.
  wn_back start "MDM started again brought the minimized window back"
  read -r x y w h < <(bounds "$MAIN")
  if [ -n "${h:-}" ]; then
    mt click "$((x + 42))" "$((y + 16))"; sleep 2.5
    wn_minimized "aqua's second button minimized the window again"
    wn_back dock "the Dock's icon brought the minimized window back"
  fi
  mdm /show theme:classic; sleep 2.5; wn_front_app
  read -r x y w h < <(bounds "$MAIN")
  if [ -n "${h:-}" ]; then
    mt click "$((x + 34))" "$((y + 14))"; sleep 2.5
    wn_minimized "macOS's own yellow button minimized the window"
    wn_back start "MDM started again brought the window back, minimized by macOS's own button"
  else
    check FAIL "windows: the main window is there with macOS's own title bar"
  fi
}

# The minimized main window, on the screen within 5 seconds of being asked for.
wn_back() { # <start|dock> <text>
  local i at=""
  kill -0 "$PID" 2>/dev/null || { check FAIL "windows: $2 (MDM ended)"; return; }
  if [ "$1" = dock ]; then
    at=$(osascript -e 'tell application "System Events" to tell application process "Dock" to get {position, size} of UI element "Mister Download Manager" of list 1' 2>&1)
    log "MDM's icon in the Dock: $at"
    at=$(echo "$at" | tr -d ' ' | awk -F, 'NF == 4 {print int($1 + $3 / 2), int($2 + $4 / 2)}')
    if [ -z "$at" ]; then check FAIL "windows: MDM's icon was found in the Dock"; return; fi
    # shellcheck disable=SC2086 # two numbers
    mt click ${at}
  else
    mdm
  fi
  for i in $(seq 10); do
    [ -n "$(bounds "$MAIN")" ] && break
    sleep 0.5
  done
  if [ -n "$(bounds "$MAIN")" ]; then check PASS "windows: $2"; else check FAIL "windows: $2 (not on the screen after 5 s)"; fi
  sleep 1
}

# Which app is the active one, for the log: MDM's process id when it is MDM.
wn_active() { log "$1: the active app is $(lsappinfo info -only pid,name "$(lsappinfo front)" 2>&1 | tr '\n' ' '), MDM is $PID"; }
# MDM's log with each dialog that opens (whether it is the main window's, and why) and each look at
# the windows' order.
WN_LOG="warn,mdm_app=info,mdm_app::dialogs=debug"

# Ten dialogs, in a copy of its own (they cover the main window's buttons): the main window
# clicked, all of them above it, in the order they had.
wn_many() {
  local DATA="$WORK/wm-data" DL="$WORK/wm-Downloads" i x y w h before right order t0 ms
  mdm_settings "$DATA" "$DL" light '"show_complete":false,"show_progress":false,"window":[30,320,940,640]'
  MDM_LOG="$WN_LOG" mdm_start "$OUT/mdm-stdout-many.log" || { check FAIL "windows: MDM started for ten dialogs"; return; }
  log "$(mt activate "$PID")"; sleep 1
  wn_active "before the first of ten dialogs"
  for i in options about find columns scheduler addurl statistics video-page rss extension; do mdm /show "$i"; sleep 1; done
  # Until they are all there: an Intel runner had seven of them after 11 s.
  for i in $(seq 30); do
    before=$(mine | grep -vx "$MAIN")
    [ "$(echo "$before" | wc -l)" -ge 10 ] && break
    sleep 0.5
  done
  wn_is "$(echo "$before" | wc -l | tr -d ' ')" 10 "ten dialogs opened"
  read -r x y w h < <(bounds "$MAIN")
  right=$(printf '%s\n%s\n' "$before" "$MAIN" | tr '\n' ' ')
  mt click "$((x + 60))" "$((y + h - 12))"
  t0=$(perl -MTime::HiRes=time -e 'printf "%.0f", time*1000')
  # The order is right before the click too: first the time the click takes to arrive. Then until
  # it is right, 5 s after the click at most: a slow runner's window server still had the main
  # window in front 1.1 s after MDM had put the ten back.
  sleep 1.5
  while :; do
    ms=$(perl -MTime::HiRes=time -e "printf '%.0f', time*1000 - $t0")
    order=$(mine | tr '\n' ' ')
    { [ "$order" = "$right" ] || [ "$ms" -ge 5000 ]; } && break
    log "$ms ms after the click, front to back: $order(main $MAIN)"
    sleep 0.2
  done
  log "the windows' order $ms ms after the click: $order(main $MAIN)"
  screen "$OUT/windows-many.png"
  mt windows "$PID" >"$OUT/windows-many.txt"
  wn_is "$order" "$right" "ten dialogs stay above the clicked main window, in their order"
  if mdm_exit; then check PASS "windows: /exit quit MDM with ten dialogs in $EXIT_SECONDS s"; else check FAIL "windows: /exit quit MDM with ten dialogs: $EXIT_SECONDS"; fi
  cp -R "$DATA/logs" "$OUT/logs-many" 2>/dev/null
  rm -rf "$DL"
}

# A dialog asked for with /show while another app is in front: /show brings the main window up with
# it, and a click there leaves the dialog above it.
wn_behind() {
  local DATA="$WORK/wb-data" DL="$WORK/wb-Downloads" about x y w h
  mdm_settings "$DATA" "$DL" light '"show_complete":false,"show_progress":false,"window":[30,320,940,640]'
  MDM_LOG="$WN_LOG" mdm_start "$OUT/mdm-stdout-behind.log" || { check FAIL "windows: MDM started to open a dialog from behind"; return; }
  mt activate "$(pgrep -x Finder | head -1)" >/dev/null; sleep 1.5
  wn_active "before /show from behind"
  if about=$(opened mdm /show about); then
    sleep 2
    wn_active "after /show from behind"
    read -r x y w h < <(bounds "$MAIN")
    mt click "$((x + 60))" "$((y + h - 12))"; sleep 2.5
    screen "$OUT/windows-behind.png"
    wn_is "$(wn_front "$about" "$MAIN")" first "a dialog opened with /show from behind another app stays above the clicked main window"
  else
    check FAIL "windows: About opened from behind another app"
  fi
  mdm_exit || check FAIL "windows: /exit quit MDM after a dialog from behind: $EXIT_SECONDS"
  cp -R "$DATA/logs" "$OUT/logs-behind" 2>/dev/null
  rm -rf "$DL"
}

wn_main() {
  local DATA="$WORK/wn-data" DL="$WORK/wn-Downloads" i
  mdm_settings "$DATA" "$DL" light '"show_complete":false,"show_progress":false,"window":[30,320,940,640]'
  mdm_start "$OUT/mdm-stdout-windows.log" || { check FAIL "windows: MDM started"; return; }
  for i in $(seq 24); do mdm /d "$BASE/gen/4K/file-$i.txt" /p "$DL" /n; done
  sleep 3; park
  shoot "$MAIN" "$OUT/windows-main.png"
  wn_menus_check
  wn_menus_elsewhere
  wn_dialog_check
  wn_title_bars
  if mdm_exit; then check PASS "windows: /exit quit MDM in $EXIT_SECONDS s"; else check FAIL "windows: /exit quit MDM: $EXIT_SECONDS"; fi
  cp -R "$DATA/logs" "$OUT/logs-windows" 2>/dev/null
  rm -rf "$DL"
}

wn_main
wn_many
wn_behind
