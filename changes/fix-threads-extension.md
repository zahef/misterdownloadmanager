### Fixed

- **Browser add-on: Threads videos on feeds, profiles and replies name their post** ([#2730](https://github.com/anefzaoui/misterdownloadmanager/issues/2730)): the **Download video** button on Threads (`threads.com` and `threads.net`) now finds each video's post link inside `data-pressable-container` (including 21-level deep feed posts, replies, quoted posts and `/t/` links), shows on short muted looping clips, uses the compact feed button in Automatic mode, and keeps direct progressive `.mp4` sources when a Threads player serves one.
