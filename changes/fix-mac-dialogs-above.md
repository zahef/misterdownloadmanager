### Fixed

- **Dialogs on a Mac stay above the main window** ([#2735](https://github.com/anefzaoui/misterdownloadmanager/issues/2735), [#3290](https://github.com/anefzaoui/misterdownloadmanager/issues/3290)):
  a click on the main window put it over a dialog still open, File Properties for example, which
  was then hard to find. A dialog opened from the main window now stays above it, as on Windows.
  Windows of their own, such as a download's progress, still go behind.
