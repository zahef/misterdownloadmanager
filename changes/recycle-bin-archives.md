### Fixed

- **An archive moved to the Recycle Bin after extracting** ([#37](https://github.com/anefzaoui/misterdownloadmanager/issues/37), in [#2661](https://github.com/anefzaoui/misterdownloadmanager/issues/2661)): a file the Recycle Bin can't take (turned off for its drive, or bigger than the bin allows) is no longer deleted for good: it stays where it is, and the download's log says it was kept. Archives and deleted downloads' files now go to the bin the same way on every system.
