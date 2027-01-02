### Fixed

- **Remote control: a change in its options, or of network, no longer loses its port** ([#2730](https://github.com/anefzaoui/misterdownloadmanager/issues/2730)):
  after another choice in **Listen on**, or when the computer joined or left a network, MDM could
  stop listening on an address it still had. Phones and paired computers couldn't reach it there
  until the next such change. MDM now keeps the port.
