### Fixed

- **Mullvad Browser on Linux: the add-on finds MDM** ([#2734](https://github.com/anefzaoui/misterdownloadmanager/issues/2734)):
  it said "MDM didn't answer" while MDM was open, and couldn't start a closed MDM. This browser
  gives the programs it starts a home folder of its own, and MDM looked for its data there; now it
  uses yours. MDM then downloads the files itself, outside a proxy set in that browser, unless you
  switch on **Send downloads through this browser's proxy or VPN extension** in the add-on's popup.
  A .torrent file opened with MDM from this browser reaches MDM too. With the AppImage
  or the .tar.gz, the add-on there says "Not connected" until you copy, as root, the file MDM makes
  when Firefox is installed too, from `~/.mozilla/native-messaging-hosts` to
  `/usr/lib/mozilla/native-messaging-hosts` (make that folder if it isn't there).
