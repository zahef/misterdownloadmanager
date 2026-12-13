### Fixed

- **Videos in pieces (HLS):** some sites put a tiny picture (a PNG) before each piece of a video, so the pieces pass as images. MDM kept the pictures in the file, and players opened it as a 1×1 image. The picture is now cut off each piece, so the file plays and seeks as a video (#3146).
