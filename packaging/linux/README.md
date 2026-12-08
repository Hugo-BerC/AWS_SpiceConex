# packaging/linux
Linux x64 packages `deb`, `rpm` and `AppImage` built on `ubuntu-latest` by `release.yml`. Build dependencies are installed with apt in the workflow (WebKitGTK 4.1, GTK 3, ayatana appindicator, rsvg, patchelf, rpm). The AppImage path is untested on a real runner so far.
Signing (optional, `release` environment): detached armored GPG signatures (`.asc`) per package from `GPG_PRIVATE_KEY` and `GPG_PASSPHRASE`. Without them the packages are named `..._UNSIGNED`.
