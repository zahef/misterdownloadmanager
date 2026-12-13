### Added

- **Delete files for good, without the Recycle Bin** ([#2661](https://github.com/anefzaoui/misterdownloadmanager/issues/2661), in [#2739](https://github.com/anefzaoui/misterdownloadmanager/issues/2739)): a new box in **Options → General**, off by default. Ticked, a finished file deleted with its download is deleted for good instead of going to the Recycle Bin (the Trash on macOS and Linux). Either way the delete question says so before anything goes, and when a file can't go to the bin (a network share or a USB stick, say) it now says why: the bin can't take it.
