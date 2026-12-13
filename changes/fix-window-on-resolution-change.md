### Fixed

- **The main window follows a resolution change**: switching the screen's resolution or display scale (for example from 1440p to 4K) while MDM is open left the main window at its old pixels, in the top-left area of the new screen, and the windows centred on it (the new-download window first) opened there too. The window now keeps its place in the screen's work area as a share of it, so a window centred on the smaller screen stays centred on the bigger one.
