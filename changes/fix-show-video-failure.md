### Fixed

- **Video download errors** ([#3943](https://github.com/anefzaoui/misterdownloadmanager/issues/3943),
  [#3917](https://github.com/anefzaoui/misterdownloadmanager/issues/3917)).
  The download log keeps the reason a video failed. The progress window shows it while
  MDM checks for a newer yt-dlp. Queues wait longer between attempts when YouTube keeps
  refusing the same video.
