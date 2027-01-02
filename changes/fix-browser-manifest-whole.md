### Fixed

- **A browser set-up cut short no longer leaves a broken entry** ([#2735](https://github.com/anefzaoui/misterdownloadmanager/issues/2735)):
  on Linux and macOS, MDM wrote the file that tells a browser where it is again at every start,
  and a browser that read it at that moment, or a set-up ended half-way, could find it empty. MDM
  now replaces it in one step, and only when something changed. When **Set it up** gets no answer
  in time, the message says how far it came.
