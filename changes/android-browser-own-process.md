### Changed

- **Android: MDM's browser runs on its own, beside the app** ([#2736](https://github.com/anefzaoui/misterdownloadmanager/issues/2736)):
  a page that stops the browser no longer stops MDM and its downloads. A browser that doesn't
  respond for several seconds is closed and opened again with its tabs; if that keeps happening, it
  stays closed and MDM says what may help. Sign-ins, tabs, history and settings stay as they are.
