# Instalasi Adinverse Studio

Tidak perlu memasang herdr dulu. Saat dibuka, Adinverse Studio mencari herdr (>= 0.8.0) di PATH. Kalau belum ada, app langsung memasangnya lewat installer resmi herdr.dev (butuh internet):

- Linux/macOS: `curl -fsSL https://herdr.dev/install.sh | sh`, ke `~/.local/bin/herdr`. Paket `.deb` ikut memasang `curl`.
- Windows: `irm https://herdr.dev/install.ps1 | iex`, ke `%USERPROFILE%\.herdr` dan PATH user.

Kalau pemasangan otomatis gagal (misalnya offline), layar "herdr belum terpasang" menampilkan pesan error, tombol "Pasang herdr", dan perintah manual di atas.

Unduh artefak dari halaman Releases.

## Windows

- `Adinverse.Studio_<versi>_x64-setup.exe`: installer NSIS, jalankan dan ikuti langkahnya.
- `Adinverse.Studio_<versi>_x64_en-US.msi`: installer MSI.
- `adinverse-studio_<versi>_windows_x64_portable.zip`: ekstrak, jalankan `adinverse-studio.exe`. Butuh WebView2 (bawaan Windows 10/11).

Build Windows tidak ditandatangani, jadi SmartScreen dapat muncul: klik More info, lalu Run anyway.

## Linux

- Debian/Ubuntu: `sudo apt install ./Adinverse.Studio_<versi>_amd64.deb`
- AppImage: `chmod +x Adinverse.Studio_<versi>_amd64.AppImage && ./Adinverse.Studio_<versi>_amd64.AppImage`

## macOS

- `Adinverse.Studio_<versi>_aarch64.dmg` untuk Apple Silicon, `Adinverse.Studio_<versi>_x64.dmg` untuk Intel.
- Seret app ke Applications.

App ditandatangani ad-hoc dan tidak di-notarize. Buka app sekali, lalu pilih System Settings > Privacy & Security > "Open Anyway" (macOS 15+; klik kanan > Open tidak lagi melewati Gatekeeper). Alternatif:

```sh
xattr -dr com.apple.quarantine "/Applications/Adinverse Studio.app"
```

## Build dari source

```sh
pnpm install && pnpm tauri build
```

## Pindah dari Herdr Shell

Adinverse Studio adalah Herdr Shell dengan nama baru. Tutup Herdr Shell sebelum membuka Adinverse Studio: di Linux app baru menunggu sampai yang lama tertutup (dengan notifikasi), di Windows dan macOS data langsung dipindahkan. Session, antrean, dan pengingat lama ikut pindah, dan entri MCP `herdr-shell` diganti otomatis dengan `adinverse-studio`. Paket `.deb` baru menggantikan `herdr-shell`, dan `herdr-shell-cli` tetap ada satu rilis sebagai shim.
