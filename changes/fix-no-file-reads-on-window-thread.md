### Fixed

- **No pause on a slow disk as a download starts or a shortcut is dropped**: starting a download and dropping an internet shortcut (a `.url` file, or a `.desktop` link on Linux) or a list of addresses on MDM, read a file on the window's own thread. On a sleeping drive or a network folder that answers slowly, the window stopped answering until the disk did. These files are now read beside the window: the window keeps drawing, the download starts once its answer is there, and a dropped shortcut opens the new download window with its address as before.
