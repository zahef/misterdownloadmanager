### Fixed

- **On a Mac, MDM's windows no longer wait for its main window** ([#2735](https://github.com/anefzaoui/misterdownloadmanager/issues/2735)):
  while the main window is in the Dock, covered or on another desktop, MDM asks for Download
  complete and its other windows itself. A main window that comes back from the Dock is drawn anew
  instead of showing the list as it was.
