### Fixed

- **A proxy script (PAC) is asked again after a minute**
  ([#2730](https://github.com/anefzaoui/misterdownloadmanager/issues/2730)): its first answer for an
  address was kept until MDM was restarted, so a script that decides by the time of day or by the
  network you are on kept sending downloads to the old proxy.
