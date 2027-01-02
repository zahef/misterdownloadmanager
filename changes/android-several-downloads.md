### Fixed

- **Android browser: a page that starts several downloads gives all of them** ([#3964](https://github.com/anefzaoui/misterdownloadmanager/issues/3964)):
  MDM's browser closes at the first one to ask about it, and what the page started after that was
  lost, so a folder given in several parts came with some missing. MDM now asks about each of them.
