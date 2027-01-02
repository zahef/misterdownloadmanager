### Fixed

- **Verify checksum: a hash written in groups is read whole** ([#2730](https://github.com/anefzaoui/misterdownloadmanager/issues/2730)):
  a SHA-256 pasted as groups of 8 digits was taken for a CRC32, its first group, and a good file
  was said not to match. Hashes in groups of 2, 4 or 8 digits are now read whole, in the command
  line's `--checksum` too.
