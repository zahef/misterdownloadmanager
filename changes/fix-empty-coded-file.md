### Fixed

- **Empty files from a server that compresses what it sends** ([#2730](https://github.com/anefzaoui/misterdownloadmanager/issues/2730)):
  an empty file (an export with no rows, an empty log) that its server marks as compressed, with a
  size of 0, downloads as an empty file, as in browsers, instead of failing with "it doesn't
  uncompress". Resume finishes one that failed that way before.
