### Fixed

- **Firefox: files whose address doesn't say their type**
  ([#2730](https://github.com/anefzaoui/misterdownloadmanager/issues/2730)): a ZIP, 7Z, RAR,
  PDF, song or video at an address such as `/dl/12345` or `download.php` stayed with Firefox when
  the server didn't name it. MDM now goes by the type the server says, and takes it when Options →
  File types lists that type.
