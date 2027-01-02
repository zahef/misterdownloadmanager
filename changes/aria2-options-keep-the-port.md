### Fixed

- **aria2 RPC: a change in its options no longer loses its port** ([#2730](https://github.com/anefzaoui/misterdownloadmanager/issues/2730)):
  ticking **Let web pages use it** or making a new secret, then OK, often left MDM without its
  port. Options said another program was using it, and no program could send a download until the
  options were changed once more. MDM now keeps the port.
