### Fixed

- **Android: a finished video or picture is in the gallery and the photo picker at once**
  ([#2736](https://github.com/anefzaoui/misterdownloadmanager/issues/2736)): MDM never told Android's
  media library about its files, so each showed up at Android's next scan, seconds to minutes later.
  A file renamed, moved, deleted or unpacked from an archive is told too. Reported by Hope-UwU.
