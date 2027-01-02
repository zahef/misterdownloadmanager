### Fixed

- **Archives: more TAR files come out whole** ([#2730](https://github.com/anefzaoui/misterdownloadmanager/issues/2730)):
  a TAR (also `.tar.gz` and `.tar.xz`) made by Python with a file of 8 GB or more in it, or, on
  Windows, one with an old file name that isn't Unicode (its unreadable letters become `�`), is no
  longer called damaged, and a sparse file (a disk image) packed by GNU tar's `tar -S` is no longer
  left out.
