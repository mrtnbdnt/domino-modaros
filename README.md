# Domino & Modaros

Two free Windows programs for garment makers:

- **Domino-Marker Making** arranges pattern pieces on fabric (marker making), by hand or automatically.
- **Modaros** opens garment patterns, edits them and shows and changes the grading. It is an early version.

## ⬇️ [Download the installer](https://github.com/mrtnbdnt/domino-modaros/releases/latest/download/Domino-Modaros-Setup.exe)

One file installs both programs. You need 64-bit Windows 10 or 11. You do not need administrator rights.

## How to install

1. Click **Download the installer** above.
2. Open `Domino-Modaros-Setup.exe` from your Downloads folder.
3. If Windows shows **"Windows protected your PC"**, click **More info**, then **Run anyway**.
   Windows shows this because the installer is not digitally signed.
4. Follow the steps on the screen, then start Domino or Modaros from the desktop or the Start menu.

**Don't want to install anything?** Download the
[portable ZIP](https://github.com/mrtnbdnt/domino-modaros/releases/latest/download/Domino-Modaros-portable.zip),
extract it, and open `domino.exe` or `modaros.exe`.

**To update:** the programs tell you when a new version is out. Click **Update**, and they download it, check it and
install it when you close them. If you have version 0.4.2 or older, download and run the installer once more by hand.

**To remove:** go to Windows **Settings → Apps**.

## What they can do

| | Domino | Modaros |
|---|---|---|
| Used for | Marker making | Viewing and editing patterns, grading |
| Opens | `.mdro`, `.MDL`, DXF-AAMA/ASTM, `.PLX`, `.dfm` | `.MDL`, DXF-AAMA/ASTM, `.mdro` |
| Saves | `.dfm`, `.PLX` (only markers opened from a `.PLX`), DXF, HP-GL `.plt`, PNG | `.MDL` (only models opened from an `.MDL`), `.mdro` |
| Not ready yet | See the [Domino guide](domino/README.md#not-done-yet) | Piece and measuring tools |

**Try Domino:** import the [sample shirt](domino/samples/demo-shirt-aama.dxf), then press **F9** to place all the
pieces. Press **Ctrl+H** to see every shortcut.

**From pattern to marker:** save your pattern in Modaros, then open it in Domino with **File > Import pieces**. Choose the
sizes, the number of garments and the cloth, and press **F9**.

**Bahasa Indonesia:** both programs start in English. In Domino choose **Display > Language / Bahasa**, in Modaros
**Config. > Language / Bahasa**. Changing it in one changes the other at its next start.

Check the marker before you cut fabric, and keep a copy of your original files.

More detail: [Domino guide](domino/README.md) · [Modaros guide](modaros/README.md)

## Updates and privacy

When a program starts, it asks this GitHub page whether there is a new version. As with any download, GitHub sees your
internet address. Nothing about you or your patterns is sent. To turn this off, open the version window (Domino:
**About**, Modaros: **?**, then **Version**) and clear **Look for updates when the program starts**.

Updates are signed. The programs refuse one that was not made by us or that was damaged on the way.

## Problems or ideas

[Open an issue](https://github.com/mrtnbdnt/domino-modaros/issues) and say what you did and what happened. Issues are
public, so do not attach confidential patterns.

## For developers

Both programs are written in Rust. You need Rust 1.88 or newer, the Visual Studio C++ build tools and PowerShell 7.

```
git clone https://github.com/mrtnbdnt/domino-modaros
cd domino-modaros
pwsh -File domino/build-installer.ps1
```

The installer and the portable ZIP are written to `domino/dist`. `release.ps1` tests, builds, signs and publishes a release.

## Licence

[MIT](LICENSE): free to use, change and share, as long as you keep the copyright and licence notice.

---

Domino and Modaros are independent projects. They are not made, approved or supported by Lectra. Diamino and Modaris
are names of Lectra products, mentioned here only to describe file compatibility.
