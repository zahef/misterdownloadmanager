### Added

- **Windows: ffmpeg comes with MDM** ([#2350](https://github.com/anefzaoui/misterdownloadmanager/issues/2350)): the installer and the zips (x64, ARM64 and 32-bit) bring MDM's own ffmpeg for their processor, and MDM puts it in place at its first start, so a video's first download fetches only yt-dlp, also behind networks that block helper downloads. It is checked against MDM's list of builds as a downloaded copy is, and updated the same way; an ffmpeg you chose, or one already there, is left as it is.
