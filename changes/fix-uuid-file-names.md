### Fixed

- **UUID-named downloads give way to the page's title** ([#3949](https://github.com/anefzaoui/misterdownloadmanager/issues/3949)):
  a file whose address ends in a standard UUID (`8-4-4-4-12` hex digits) is now treated as a
  meaningless token by both the engine and the browser add-on, so it uses the server's
  `Content-Disposition` name or the page's title instead of keeping the UUID.
