### Fixed

- **Excluded sites: a site pasted as an address, or with letters beyond ASCII, is left to the browser**
  ([#1049](https://github.com/anefzaoui/misterdownloadmanager/issues/1049)): `https://example.com`
  in Options → File types' list covers the site's subdomains as `example.com` does, and a name such
  as `bücher.de` or `*.пример.рф` works. The same for the sites the video button stays off.
