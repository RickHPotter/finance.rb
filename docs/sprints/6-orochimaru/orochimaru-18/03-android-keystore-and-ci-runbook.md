# OROCHIMARU-18 — Android Keystore & CI Release Runbook

## Why `v0.3.0` Had No `.apk`

- `.github/workflows/rust_ci.yml` currently only packages desktop installers (`ubuntu-24.04` `.AppImage`/`.deb` and `windows-latest` `.exe`/`.msi`).
- Android APKs are currently built locally via `bin/desktop-release android` (and automatically as part of `make deploy-rust` when `--if-available` detects all local Android prerequisites).

## Keystore Continuity (Other PC → This PC)

To allow in-place upgrades over APKs already installed on your phone (without uninstalling first), reuse the exact same release keystore:

1. On the other PC where the previous APK was signed, locate:
   - `~/.config/finance-android/release.keystore`
   - `~/.config/finance-android/keystore.env`
2. Copy both files to `~/.config/finance-android/` on this PC and lock down permissions:
   ```bash
   mkdir -p ~/.config/finance-android
   chmod 700 ~/.config/finance-android
   chmod 600 ~/.config/finance-android/release.keystore ~/.config/finance-android/keystore.env
   ```
3. Never commit `release.keystore` or `keystore.env` to the repository.

*(If you skip copying the keystore, `bin/desktop-release android` will generate a new persistent keystore on this PC, which requires a one-time uninstall of the old APK on Android before installing the new one.)*

## Local Prerequisites on Ubuntu (`make deploy-rust` / `make desktop-android`)

- OpenJDK 17 (`JAVA_HOME`)
- Android SDK (`ANDROID_HOME=~/Android/Sdk`), NDK (`ANDROID_NDK_HOME`), and `build-tools` containing `zipalign` and `apksigner`
- Rust Android targets:
  ```bash
  rustup target add aarch64-linux-android armv7-linux-androideabi i686-linux-android x86_64-linux-android
  ```

Build and attach the signed APK to a release:

```bash
# Android APK only (attached to existing v0.3.0 release)
make desktop-android PUBLISH=v0.3.0

# Full local Linux + Windows + Android APK build + release + deploy
make deploy-rust
```

## Future CI Automation (`android-release` Job in `.github/workflows/rust_ci.yml`)

To have `v*` tag releases automatically publish `30Fev_<version>_universal.apk` alongside Linux and Windows installers:

1. Encode the keystore and add GitHub repository secrets:
   ```bash
   base64 -w 0 ~/.config/finance-android/release.keystore
   ```
   Create secrets:
   - `ANDROID_KEYSTORE_BASE64` — base64-encoded `release.keystore`
   - `ANDROID_KEYSTORE_PASS` — value from `keystore.env`
   - `ANDROID_KEY_PASS` — value from `keystore.env`
   - `ANDROID_KEYSTORE_ALIAS` — value from `keystore.env` (default `finance-release`)
2. Add an `android-release` job on `ubuntu-24.04` that installs JDK 17, Android SDK/NDK, and Rust Android targets, decodes the keystore to a temp file, runs `cargo tauri android build --apk`, zipaligns + signs with `apksigner`, and uploads `finance-desktop-Android`.
3. Download `finance-desktop-Android` inside `publish-desktop-release` (already covered by `pattern: finance-desktop-*`) so the `.apk` is attached to every `v*` GitHub Release.
