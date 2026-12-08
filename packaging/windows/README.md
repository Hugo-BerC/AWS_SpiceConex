# packaging/windows
Windows x64 installer: NSIS, per-user (`installMode: currentUser`, no administrator rights), configured by `crates/app/tauri.release.conf.json`. MSI is not built (WiX is not provisioned, backlog B67).
Build: see `release/README.md`. Signing (optional): Authenticode through `bundle.windows.certificateThumbprint`, set by `release.yml` from the secrets `WINDOWS_CERTIFICATE` and `WINDOWS_CERTIFICATE_PASSWORD` in the `release` environment. Without them the installer is named `SpiceConex_<version>_windows_x64_UNSIGNED.exe`.
