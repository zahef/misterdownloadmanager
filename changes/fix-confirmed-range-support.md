### Fixed

- **Downloads from servers that sometimes ignore a range** ([#4108](https://github.com/anefzaoui/misterdownloadmanager/issues/4108))
  When one connection gets the whole file and another is still asking for a part, MDM gives that part time to arrive before switching to one connection.
