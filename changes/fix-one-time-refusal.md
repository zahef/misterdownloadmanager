### Fixed

- **One-time export links: short text refusals (200 OK) are no longer saved as the file** ([#2730](https://github.com/anefzaoui/misterdownloadmanager/issues/2730)):
  when a one-time link (such as an `.xlsx` export) returned a short plain-text refusal instead of a binary format with a known header signature, MDM saved the refusal text as the finished file; it now fails with a clear message or falls back to the browser's final address.
