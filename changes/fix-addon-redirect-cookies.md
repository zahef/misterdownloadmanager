### Fixed

- **Browser add-on: the sign-in stays with a download its site redirects**
  ([#1540](https://github.com/anefzaoui/misterdownloadmanager/issues/1540)): a link that led from
  http:// to https://, or to another folder, on the same site could reach MDM without the cookies
  the file needs, so the site refused it or sent its sign-in page instead. MDM now gets the cookies
  of every address the link went through.
