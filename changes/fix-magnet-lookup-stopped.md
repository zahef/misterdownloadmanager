### Fixed

- **Magnet links looked up while nothing else ran** (Play in Addons, Link grabber, an RSS rule, a
  paired device) no longer end in "no peer sent the torrent's file list in time" with peers there:
  the torrent engine was stopped as idle under the look-up. A magnet link without trackers, or with
  UDP ones alone, also asks your own trackers and the public list, when they are set in Torrent
  settings. A film that can't be looked up says so as Addons, not Link grabber.
