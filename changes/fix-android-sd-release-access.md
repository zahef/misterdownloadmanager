### Fixed

- **Android: access to a folder you no longer use is given back**
  ([#2736](https://github.com/anefzaoui/misterdownloadmanager/issues/2736)): each folder picked on
  an SD card or a USB drive stayed open to MDM for good, also after you chose another. MDM now gives
  the access back the next time it starts, once no setting and no download in the list is in that
  folder.
