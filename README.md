# Game Addons

109 tools for gaming on Windows in one app: clipping, recording, an app mixer, downloads, converters and more.

Game Addons is a modified version of [QUANT](https://github.com/noqter/QUANT) by noqter, used under the MIT license. It is not affiliated with or supported by the original project.

![Game Addons, tool list](docs/game-addons.png)

## What's different from QUANT

- **Wallpaper:** a picture, video or GIF on your desktop. Drag a box to choose the part that fits your screen.
- **Theme:** Windows dark mode and a transparent Start menu, taskbar, Terminal and File Explorer. The Start menu and taskbar blur was made for this app, its source is in `shell-blur`.
- **Font look:** a custom font for Windows, apps, websites and documents. Add your own font packs as TTF, OTF or ZIP.
- **Remote control:** see and control this PC from a phone or another computer on the same Wi-Fi. Each connection has to be approved with a code.
- **Spotify look:** themes, colours, fonts and your own CSS for the desktop version of Spotify, with one button to undo it.
- **QR scanner:** reads QR codes from your screen, a picture or the clipboard.
- **Corner picture:** 13 animated characters for the corner of the app, or your own GIF from a link or file.
- **Optimiser:** Game Mode, power mode, mouse acceleration, startup apps and temporary files in one place, with undo for every setting.
- **GIF from link:** paste a Tenor, Giphy or direct link and save the GIF.
- **New look:** slate and ice blue colors, a kung fu cat in the corner and a matching icon.
- **Reports** go to Discord through a small relay.
- **No update checks.** QUANT's updater would have replaced this version.

![Wallpaper](docs/wallpaper.png)

![Theme](docs/theme.png)

![Remote control](docs/remote.png)

![Spotify look](docs/spotify.png)

## Before you use Theme, Font look or Wallpaper

- File Explorer blur loads [ExplorerBlurMica](https://github.com/Maplespe/ExplorerBlurMica) into File Explorer. If Explorer keeps crashing, hold <kbd>Esc</kbd> while opening it, then turn blur off in the app.
- Windows hides blur while Energy saver is on.
- Apps you open after changing the font use it right away, the rest follows after a restart. Terminals, code, and sites or apps that bring their own font keep it. Documents in Arial, Calibri and similar fonts look and print differently until you turn that switch off. Your original font settings are saved first. Choose **Windows default** to restore them.
- File Explorer blur and font changes ask for administrator permission.
- Video wallpapers play without sound and pause during games, behind full windows and while Energy saver is on. Your Windows wallpaper setting is never changed.

## Before you use Remote control or Spotify look

- Remote control works only on your own network. The browser on the other device shows a certificate warning because the address is your own PC. Leaving the tool ends the session.
- Spotify look needs the version from Spotify's website. Windows locks the files of the Microsoft Store version. A Spotify update brings the normal look back, so apply it again.
- Spotify look changes colours, fonts and layout only. It doesn't block ads or unlock Premium.

## Download

1. Get the ZIP from the [latest release](https://github.com/gbamho-star/game-addons/releases/latest).
2. Extract the whole folder and open `Game Addons.exe`. Keep the `tools` folder next to it.

Windows may warn about an unknown publisher because the app isn't signed. Before you move or delete the app, turn every blur and the wallpaper off and choose the **Windows default** font.

## Build it

You need 64-bit Windows 10 or 11, [Rust](https://rustup.rs) and the Visual Studio Build Tools with the C++ workload.

1. Install [QUANT](https://github.com/noqter/QUANT/releases/latest). FFmpeg and the other helper programs are too large for this repository, so they are copied from there.
2. In PowerShell, open this folder and run:

   ```powershell
   .\restore-tools.ps1 -Installed
   .\sestavit.ps1
   ```

3. Open `Game Addons.exe`. Keep the `tools` folder next to it.

**Send report** in the app posts to a small [Cloudflare Worker](report-relay), which passes the report on to Discord. The webhook address stays in the Worker and never ships with the app. For your own build, deploy the Worker, set its `WEBHOOK` secret and put its address in `report-relay.txt`.

The Linux code from QUANT is still here, but this version is only built and tested on Windows. Other pages in `docs` describe the original app.

## Credits

- [QUANT](https://github.com/noqter/QUANT) by noqter and contributors, [MIT license](LICENSE)
- [ExplorerBlurMica](https://github.com/Maplespe/ExplorerBlurMica) by Maplespe, LGPL 3.0
- [Pixelify Sans](https://github.com/eifetx/Pixelify-Sans), SIL Open Font License 1.1
- Kung fu cat GIF from [Tenor](https://tenor.com/en-GB/view/cat-ai-kung-fu-kung-fu-cat-boxing-gif-13488475315798308216)

Everything else is listed in [THIRD_PARTY.md](THIRD_PARTY.md).
