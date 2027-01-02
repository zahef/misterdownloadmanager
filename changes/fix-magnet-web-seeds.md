### Fixed

- **Torrents: a magnet link's web seeds are used**
  ([#2155](https://github.com/anefzaoui/misterdownloadmanager/issues/2155)): when a magnet link names
  web servers that hold the torrent's files (`ws=`), MDM now downloads from them too, as it already
  did for a `.torrent` file's, so a torrent with few peers no longer crawls or stops.
