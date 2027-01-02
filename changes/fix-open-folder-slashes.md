### Fixed

- **Open folder after `/p "E:/DOWNLOAD/test"`** ([#3848](https://github.com/anefzaoui/misterdownloadmanager/issues/3848)):
  on Windows, a download whose folder was given with `/` (on the command line, by a script or by
  another program) was saved in the right place, but **Open folder** showed another one: Explorer
  doesn't read `/`. It now works with both kinds of slash, for downloads already in the list too.
