### Fixed

- **Your own `.old` files stay in MDM's folder** ([#3037](https://github.com/anefzaoui/misterdownloadmanager/issues/3037)): MDM cleaned up after an update at every start by removing everything whose name ends in `.old` in its folder and the folders in it, so a `notes.old` or a `backup.old` folder kept beside a portable copy went too. It now removes only the files its own update set aside. An update that can't put one of its files in place also puts back the ones it had already replaced, instead of leaving a mix of two versions.
