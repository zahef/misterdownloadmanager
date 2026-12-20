### Fixed

- **Videos:** a video whose picture and sound yt-dlp couldn't join (it couldn't run ffmpeg) no longer fails with only "yt-dlp said it saved the file, but it isn't there": it says ffmpeg couldn't be used and that both parts are kept in the folder. For any other cause, the message ends with yt-dlp's last warning (#3540, #3212).
