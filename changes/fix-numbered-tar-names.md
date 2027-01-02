### Fixed

- **Archives: a `.tar.gz` downloaded a second time is unpacked too** ([#2730](https://github.com/anefzaoui/misterdownloadmanager/issues/2730)):
  extracting `tool.tar (1).gz`, the name MDM gives the second `tool.tar.gz`, gives the files in it
  and no longer one file without an extension, `tool.tar (1)`. The same for `.tar.xz`.
