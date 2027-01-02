### Fixed

- **A queue no longer starts hours early after the computer slept past midnight**
  ([#3043](https://github.com/anefzaoui/misterdownloadmanager/issues/3043)): with a start at 23:00
  on Mondays only, or once on a date, waking the computer that morning started the queue at once. It
  now waits for its time.
