### Fixed

- **A good RAR no longer called damaged when 7-Zip can't read RAR** ([#3951](https://github.com/anefzaoui/misterdownloadmanager/issues/3951)):
  the 7-Zip some systems ship, such as Fedora's, is built without RAR. Its test of a RAR now ends
  as not tested, without the **Damaged archive** window, and extracting one says that 7-Zip
  couldn't open it, not that it is damaged.
