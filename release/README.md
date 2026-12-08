# release
Release assets are generated, never committed. Outputs: `release/out/` (intermediate notices, git-ignored) and `dist-release/` (final directory: installer, `SHA256SUMS`, two CycloneDX SBOMs, `THIRD_PARTY_NOTICES`, `RELEASE_NOTES_UNSIGNED.txt`).
Local build (Windows, unsigned NSIS), from the repository root:
1. `cd ui && npm ci --ignore-scripts && npm run build`
2. `cargo about generate --locked --fail about.hbs -c about.toml --manifest-path crates/app/Cargo.toml -o release/out/rust-notices.txt`, then `node scripts/make-notices.mjs --rust release/out/rust-notices.txt --out release/out/THIRD_PARTY_NOTICES`
3. `cd crates/app && cargo tauri build --config tauri.release.conf.json --bundles nsis --ci --no-sign -- --locked` (tauri-cli 2.13.0; the overlay turns bundling on, `tauri.conf.json` keeps `bundle.active=false`)
4. `node scripts/stage-release.mjs --bundle target/release/bundle --out dist-release`, copy the SBOMs and `THIRD_PARTY_NOTICES` into `dist-release/`, then `node scripts/make-checksums.mjs dist-release` and `node scripts/check-release-assets.mjs dist-release`.
CI does the same per OS in `.github/workflows/release.yml` (manual start only, never publishes). Tools: `cargo-about` 0.9.3, `cargo-cyclonedx` 0.5.10, `tauri-cli` 2.13.0, `@cyclonedx/cyclonedx-npm` 7.0.1. Every artifact is named `*_UNSIGNED` unless the owner supplied signing secrets to the `release` environment. See `docs/16-packaging-distribution.md` and `docs/release/m7-checklist.md`.
