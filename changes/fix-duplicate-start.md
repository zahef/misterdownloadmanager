### Fixed

- **Clicking the same download again opens no second Download File Info window** ([#3107](https://github.com/anefzaoui/misterdownloadmanager/issues/3107)): a file host that gives every click a new signed address (OneDrive, Google Drive and others) made each click on the same file open another window, with a numbered name (`file (1).zip`, `file (2).zip`). Now the window already open for it comes to the front instead, as it did for the same address: the same site, the same name and the same size (or, with no size, the same address but for its query) are the same file.
