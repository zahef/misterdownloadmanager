### Added

- **An unfinished download whose saved bytes don't match the server's can be repaired:** when the
  server gives nothing to tell the file's version by, MDM asks: download the whole file again, or,
  with the file's checksum, only the damaged parts. The finished file must match the checksum, so
  a damaged file is never given as complete. On the command line: `resume --repair safe|unsafe`
  and `repair <file>.mdm.json`.
