### Fixed

- **Saved sign-ins outlive a list that can't be read** ([#3036](https://github.com/anefzaoui/misterdownloadmanager/issues/3036)): when the download list couldn't be read, MDM put it aside and started empty, and its first save removed every saved sign-in (proxy, debrid, sites) from the system's keychain, so the list put back found none of them. They now stay as long as the copy put aside is there, and the list's older copies that can't be read either are put aside with it instead of being written over.
