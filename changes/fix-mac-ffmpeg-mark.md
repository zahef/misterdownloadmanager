### Fixed

- **macOS blocked MDM's own ffmpeg** ([#3710](https://github.com/anefzaoui/misterdownloadmanager/issues/3710)):
  on a Mac, the ffmpeg and Node.js MDM installs could keep the mark macOS puts on downloaded files,
  and macOS then stopped them from starting. MDM now takes the mark off the files it has checked
  against their published checksum, and off nothing else.
