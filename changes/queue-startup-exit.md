### Fixed

- **A queue that starts with MDM no longer closes it at every start** ([#2736](https://github.com/anefzaoui/misterdownloadmanager/issues/2736)):
  with a queue set both to start when MDM starts and to close MDM when it is done, and nothing
  left to download in it, the Android app closed the moment it opened, so nobody could change the
  setting. The queue's "when done" (close MDM, turn off the computer, open a file) now follows a
  start with MDM only when the queue finished a download. A queue started by hand or at its time
  does what it did before.
