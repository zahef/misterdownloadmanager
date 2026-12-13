### Changed

- **Linux: Show in folder opens your file manager** ([#2673](https://github.com/anefzaoui/misterdownloadmanager/issues/2673)): when you chose another file manager for folders than the one that answers the desktop's "show this file" request (Nemo or Thunar on GNOME, Nautilus on KDE Plasma), **Show in folder** and **Open folder** open the folder in the one you chose. It opens without the file selected, as there is no way to ask for that which every file manager understands. Nothing to set: MDM reads the same choice your desktop does.
