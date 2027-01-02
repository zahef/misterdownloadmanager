### Fixed

- **An update stopped half-way on a Mac left its disk image open** ([#2735](https://github.com/anefzaoui/misterdownloadmanager/issues/2735)):
  when MDM ended while it was copying its new version, the update's disk image stayed open and
  the half-copied app stayed beside MDM, also after later updates. MDM now closes the one and
  removes the other the next time it starts.
