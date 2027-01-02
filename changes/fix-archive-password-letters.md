### Fixed

- **Archives: passwords and file names with other letters than English** ([#2730](https://github.com/anefzaoui/misterdownloadmanager/issues/2730)):
  on Windows the right password of a 7z or RAR archive was called wrong when it had a letter such
  as ß, é or я, and a damaged file with such a name in a ZIP couldn't be downloaded again on its
  own. MDM and 7-Zip now read each other's text the same way.
