### Added

- **FileKeeper (`filekeeper.net`) direct link resolver** ([#2740](https://github.com/anefzaoui/misterdownloadmanager/issues/2740)):
  resolves public `filekeeper.net` links by reading the `/download?f=...` countdown element,
  waiting the bounded server-side countdown, posting `op=download2`, and following the redirect to
  the file server without replaying FileKeeper cookies onto `fetchio.cc`. Pages requiring a captcha
  or password are refused as needing the browser.
