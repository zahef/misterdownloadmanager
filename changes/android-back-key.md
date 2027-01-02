### Fixed

- **Android: the Back key on phones that send only the key** ([#3966](https://github.com/anefzaoui/misterdownloadmanager/issues/3966)):
  on Android 13 and later MDM waited for the system's own Back message and dropped the key itself,
  so on a system with that message turned off, Back did nothing in MDM's pages. The key now works
  there too, and one press still goes back once.
