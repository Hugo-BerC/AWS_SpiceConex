# M7 Windows installer smoke (local, 2026-12-08)

Host: Windows 11 x64 with WebView2, no admin rights, no AWS credentials, no network use by the app. Installer: the unsigned NSIS build of version 0.0.0 produced by `cargo tauri build --config tauri.release.conf.json --bundles nsis --ci --no-sign -- --locked` (4.7 MiB, `target/release/bundle/nsis/SpiceConex_0.0.0_x64-setup.exe`). Paths below show `<tmp>` for the user temp directory.

Scope: this proves the Windows NSIS per-user install on one machine. It says nothing about macOS or Linux (see `docs/release/m7-checklist.md`). The installer is unsigned, so SmartScreen behaviour was not tested.

## 1. Scripted smoke: `node tests/smoke/run.mjs <installer> --seconds 10`

```
smoke: platform win32, version 0.0.0, installer SpiceConex_0.0.0_x64-setup.exe
smoke: no SHA256SUMS next to the installer: checksum step skipped
smoke: installed to a temp per-user directory
smoke: found app.exe (20109312 bytes)
smoke: --self-check output matched
smoke:   self-check: 18 allowlisted commands
smoke:   self-check: demo banner state = visible
smoke:   self-check: context demo 123456789012 us-east-1, fleet 1000 of 1000 nodes
smoke:   self-check: preflight connect_allowed = true
smoke:   self-check: no network: demo wiring names no network adapter and no AWS call was made
smoke:   self-check: ok
smoke: installed product version 0.0.0
smoke: demo window process 16772 alive after 10s
smoke: uninstalled: app files gone, user data untouched
smoke: PASS
```

Exit code 0. The install used `/S /D=<tmp>\spiceconex-smoke-*\app` (currentUser mode, no elevation prompt). The uninstall used `uninstall.exe /S _?=<dir>` and the directory was removed. A sentinel file in the app data directory (`%APPDATA%\io.github.hugo-berc.spiceconex`) survived the uninstall, then the script deleted it. The checksum step is covered in CI where `dist-release/SHA256SUMS` exists, and by `scripts/make-checksums.test.mjs`.

## 2. DevTools check that the real window renders

Method: `.agents/tasks/b60/smoke.md`. The installed `app.exe` was started with `SPICECONEX_DEMO=1` and `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9222` (loopback only, both variables removed from the shell right after the start). Playwright `connectOverCDP` reloaded the page and read the DOM.

```
{
 "url": "http://tauri.localhost/",
 "title": "AWS SpiceConex",
 "frozen": true,
 "rootChildren": 1,
 "rootTextHead": "DEMO MODE: synthetic data, no AWS connection is made PROFILE none ACCOUNT none REGION none PRINCIPAL none PROFILE demo (",
 "uncaughtExceptions": []
}
```

This confirms the custom protocol is active in the installed release build (the page is served from `tauri.localhost`, not a dev server), the UI renders, `Object.prototype` is frozen (`freezePrototype`), the demo banner shows, and no uncaught exception was raised. The debug flag is not part of the product.

## 3. Cleanup

After each run: the install directory was gone (`Test-Path` false), the recorded PIDs (16772 for the scripted run, 23596 for the DevTools run) were no longer running, no process named `app` or `SpiceConex` remained, nothing listened on port 9222, and the temporary files were deleted. Processes were stopped only by their recorded PID with `taskkill /T`.
