### Fixed

- **aria2 RPC: a download's start is told from the first moment** ([#2730](https://github.com/anefzaoui/misterdownloadmanager/issues/2730)):
  a program that connected over WebSocket and added a download at once sometimes never heard that
  it had started, or finished if it was a small one. MDM looked at its downloads for the first time
  only after the connection was open; it now looks before.
