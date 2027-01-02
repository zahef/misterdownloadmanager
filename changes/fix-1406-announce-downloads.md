### Added

- **Screen readers announce a download that finished or failed**: from the main window, whether
  **Download complete** is shown or not, a polite live region says the file's name and how it
  ended, so it is heard without moving the focus. A failure is also said in the download's own
  progress window while that one is in front. When more than three end at once, it says how many;
  a file that a queue keeps trying again is announced the first time it fails. A stop is the
  person's own doing and isn't announced. Always on; only screen readers hear it, while MDM is
  the program in front
  ([#1406](https://github.com/anefzaoui/misterdownloadmanager/issues/1406)).
