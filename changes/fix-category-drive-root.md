### Fixed

- **A category's folder on a drive's root** ([#3043](https://github.com/anefzaoui/misterdownloadmanager/issues/3043)):
  a category whose folder was set to `D:\` in its own window (Add category or Properties) was saved as
  `D:`. Windows reads that as the program's current folder on that drive, so downloads could land in
  MDM's own folder. The root is now kept, `/` on Linux and macOS too. A category already saved as `D:`
  is put right when its Properties are closed with OK.
