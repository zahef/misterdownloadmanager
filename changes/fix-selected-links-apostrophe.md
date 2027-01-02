### Fixed

- **Browser add-on: Download selected links reads an address with an apostrophe whole**
  ([#3043](https://github.com/anefzaoui/misterdownloadmanager/issues/3043)): from selected text with
  `https://…/Don't%20Stop.mp3` in it, Link grabber got `https://…/Don`, and a magnet link with an
  apostrophe in its name lost the trackers after it.
