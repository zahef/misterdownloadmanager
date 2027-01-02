### Fixed

- **RSS rules: old articles of a very long feed are no longer downloaded**
  ([#2732](https://github.com/anefzaoui/misterdownloadmanager/issues/2732)): MDM remembered 1000
  articles of a feed, so in a longer one some of the old ones counted as new at every check, and a
  rule started downloading them. It now remembers every article the feed lists, however many.
