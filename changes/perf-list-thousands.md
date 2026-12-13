### Changed

- **A download list of thousands stays fast** ([#2726](https://github.com/anefzaoui/misterdownloadmanager/issues/2726)): the list makes only the rows on the screen at each frame, not one for every download, and a column filter reads only its own column. With 10,000 downloads a frame of the main window takes about 4 ms instead of about 41, so the list scrolls, sorts and filters without a pause, and MDM takes less processor time while downloads run. The list looks and works as before.
