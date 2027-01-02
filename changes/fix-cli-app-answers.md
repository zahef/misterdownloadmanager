### Fixed

- **Command line: a command the app didn't take says so**
  ([#2739](https://github.com/anefzaoui/misterdownloadmanager/issues/2739)): when MDM is busy,
  closing, stuck in a dialog or refuses the request, `pause`, `remove`, `status` and the other
  commands for the running app now fail with exit code 1 and the reason (`{"error"}` with
  `--json`), instead of printing a bare word such as `busy` and ending as if it had worked.
