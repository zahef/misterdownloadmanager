### Added

- **Playlists: a Subtitles row, as a single video has** ([#2670](https://github.com/anefzaoui/misterdownloadmanager/issues/2670)): the playlist window's **Subtitles** applies to every video of the list: **All the uploader's**, the language chosen last time, your interface language or English, from the uploader or the site's automatic captions, saved beside each video or put into it with ffmpeg. A video without that language is saved without subtitles. The command line's `playlist-get` takes `--subs`, `--auto-subs` and `--embed-subs`.
