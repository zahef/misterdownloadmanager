### Fixed

- **On Windows, local addresses skip the system's proxy, as in browsers**
  ([#2730](https://github.com/anefzaoui/misterdownloadmanager/issues/2730)): with "Use system
  settings", a download from this computer (`localhost`) goes straight to it, and so does one from
  a name on the local network (`http://nas/`) when Windows' "Don't use the proxy server for local
  (intranet) addresses" is ticked.
