# Game Addons

102 tools for gaming on Windows in one app: clipping, recording, an app mixer, downloads, converters and more.

Game Addons is a modified version of [QUANT](https://github.com/noqter/QUANT) by noqter, used under the MIT license. It is not affiliated with or supported by the original project.

![Game Addons, tool list](docs/game-addons.png)

## What's different from QUANT

- **Explorer look:** blur for File Explorer, a Windows dark mode switch and a custom Windows font. Add your own font packs as TTF, OTF or ZIP.
- **GIF from link:** paste a Tenor, Giphy or direct link and save the GIF.
- **New look:** slate and ice blue colors, a kung fu cat in the corner and a matching icon.
- **Reports** can go to your own Discord channel.
- **No update checks.** QUANT's updater would have replaced this version.

![Explorer look](docs/explorer-look.png)

## Before you use Explorer look

- Blur loads [ExplorerBlurMica](https://github.com/Maplespe/ExplorerBlurMica) into File Explorer. If Explorer keeps crashing, hold <kbd>Esc</kbd> while opening it, then turn blur off in the app.
- Windows hides blur while Energy saver is on.
- The font applies to most of Windows after a restart. Your original font settings are saved first. Choose **Windows default** to restore them.
- Blur and font changes ask for administrator permission.

## Download

1. Get the ZIP from the [latest release](https://github.com/gbamho-star/game-addons/releases/latest).
2. Extract the whole folder and open `Game Addons.exe`. Keep the `tools` folder next to it.

Windows may warn about an unknown publisher because the app isn't signed. Before you delete the app, turn blur off and choose the **Windows default** font.

The Report button is off in this download. It works in builds that have a Discord webhook set.

## Build it

You need 64-bit Windows 10 or 11, [Rust](https://rustup.rs) and the Visual Studio Build Tools with the C++ workload.

1. Install [QUANT](https://github.com/noqter/QUANT/releases/latest). FFmpeg and the other helper programs are too large for this repository, so they are copied from there.
2. In PowerShell, open this folder and run:

   ```powershell
   .\restore-tools.ps1 -Installed
   .\sestavit.ps1
   ```

3. Open `Game Addons.exe`. Keep the `tools` folder next to it.

To receive reports in Discord, put your webhook address in `report-webhook.txt` before you build. Git ignores that file. The address ends up inside the exe, so anyone you share the exe with could find it.

The Linux code from QUANT is still here, but this version is only built and tested on Windows. Other pages in `docs` describe the original app.

## Credits

- [QUANT](https://github.com/noqter/QUANT) by noqter and contributors, [MIT license](LICENSE)
- [ExplorerBlurMica](https://github.com/Maplespe/ExplorerBlurMica) by Maplespe, LGPL 3.0
- [Pixelify Sans](https://github.com/eifetx/Pixelify-Sans), SIL Open Font License 1.1
- Kung fu cat GIF from [Tenor](https://tenor.com/en-GB/view/cat-ai-kung-fu-kung-fu-cat-boxing-gif-13488475315798308216)

Everything else is listed in [THIRD_PARTY.md](THIRD_PARTY.md).
