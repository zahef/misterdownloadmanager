### Fixed

- **Sites Logins for a server on its own port** ([#2730](https://github.com/anefzaoui/misterdownloadmanager/issues/2730)):
  a login saved in Options → Sites Logins for an address with a port (`nas.local:5001`) was listed
  but never used, so its downloads ended in "401 Unauthorized". It is now sent to that server on
  that port only. A name or a path typed with letters such as ü, or with a space
  (`bücher.example`, `nas.local/My files`), works too.
