### Added

- **Torrents: protocol encryption, web seeds, and a stop once enough other seeds share**
  ([#2654](https://github.com/anefzaoui/misterdownloadmanager/issues/2654),
  [#2155](https://github.com/anefzaoui/misterdownloadmanager/issues/2155),
  [discussion #2746](https://github.com/anefzaoui/misterdownloadmanager/discussions/2746)):
  **Torrent settings → Encryption** encrypts connections to peers over TCP and uTP (**Prefer
  encrypted connections** by default, **Require encrypted connections**, or **Off**), with
  qBittorrent and the other clients built on libtorrent too, and a torrent's Peers tab says which
  are encrypted. A torrent that names web servers holding its files
  (a `.torrent` file's `url-list`, a magnet link's `ws=`) downloads pieces from them too, checked
  like any peer's; one that sends bad data is dropped, and the Peers tab lists them. **Stop sharing
  once other seeds reach** stops sharing a finished torrent once that many others have all of it,
  as its trackers and peers report (off by default).
