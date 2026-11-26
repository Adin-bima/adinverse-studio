# Instalasi Herdr Shell

Prasyarat: herdr >= 0.8.0 terpasang di mesin.

Unduh artefak dari halaman Releases.

## Windows

- `Herdr.Shell_<versi>_x64-setup.exe`: installer NSIS, jalankan dan ikuti langkahnya.
- `Herdr.Shell_<versi>_x64_en-US.msi`: installer MSI.
- `herdr-shell_<versi>_windows_x64_portable.zip`: ekstrak, jalankan `herdr-shell.exe`. Butuh WebView2 (bawaan Windows 10/11).

Build Windows tidak ditandatangani, jadi SmartScreen dapat muncul: klik More info, lalu Run anyway.

## Linux

- Debian/Ubuntu: `sudo apt install ./Herdr.Shell_<versi>_amd64.deb`
- AppImage: `chmod +x Herdr.Shell_<versi>_amd64.AppImage && ./Herdr.Shell_<versi>_amd64.AppImage`

## macOS

- `Herdr.Shell_<versi>_aarch64.dmg` untuk Apple Silicon, `Herdr.Shell_<versi>_x64.dmg` untuk Intel.
- Seret app ke Applications.

App ditandatangani ad-hoc dan tidak di-notarize. Buka app sekali, lalu pilih System Settings > Privacy & Security > "Open Anyway" (macOS 15+; klik kanan > Open tidak lagi melewati Gatekeeper). Alternatif:

```sh
xattr -dr com.apple.quarantine "/Applications/Herdr Shell.app"
```

## Build dari source

```sh
pnpm install && pnpm tauri build
```
