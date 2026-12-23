<img src="icons/logo.svg" width="96" alt="">

# DeckHand

Drive a Windows PC from the sofa with a DualSense. DeckHand waits in the tray, and when the pad connects
over USB or Bluetooth it becomes a mouse, a keyboard and a full-screen launcher.

## Getting it

From the **Releases** page, take one of these. Neither needs admin rights.

- **DeckHand-Setup.exe** installs it, with a Start menu entry and, if you like, starting with Windows.
  Remove it again under Windows Settings, Apps.
- **DeckHand.exe** is the whole app in one file. Put it anywhere and run it.

The files aren't signed, so Windows SmartScreen may warn about them. DeckHand needs Windows 11 and
WebView2, which Windows 11 comes with.

## The essentials

| Button | What it does |
| --- | --- |
| **PS** | Opens or closes the deck: open windows, apps, PC shortcuts, films |
| **PS, held** | Pauses DeckHand so the pad doesn't touch the PC. Hold again to resume. In a game, opens the deck |
| **Left stick / touchpad** | Moves the pointer |
| **Cross, R2, touchpad press or tap** | Clicks. Hold to drag |
| **Square, two-finger tap** | Right-clicks |
| **Right stick, two fingers** | Scrolls. Pinch to zoom |
| **L2, held** | Aim the pointer by turning the pad |
| **Options** | Start menu. D-pad moves, Cross opens, Triangle brings up the keyboard to search |
| **Triangle** | On-screen keyboard |
| **L1 / R1** | Previous or next window. Browser tabs when a browser is in front |
| **R3** | Enter |
| **Create, tapped** | Screenshot |
| **Create, held** | Shows a second set of shortcuts: copy, paste, undo, snap, virtual desktops, zoom, close |

Buttons change with the app in front, and the pad's lightbar shows which set is active:

- **Blue: Desktop and Menus.**
- **Green: Browser.** Circle goes back.
- **Orange: Movies and Web video.** Cross plays and pauses, left and right skip, up and down change the
  volume. In VLC, mpv and MPC, L2 and R2 rewind and fast-forward; squeeze harder to go faster.
- **Pink: Game.** The game gets the pad, as an Xbox pad.

With the pointer over the taskbar the buttons always click, whatever is playing, so you can switch apps
from there too.

Every button can be changed under **Controls** in the deck. **Settings** has speeds, vibration, starting
with Windows, and which set of controls an app gets.

## Games

For its touchpad, tilt and triggers, DeckHand switches the pad to its full mode. Over Bluetooth, many
games can't read a pad in that mode, and it stays in it until it reconnects. So DeckHand shows games a
virtual Xbox pad instead, which needs a free driver, [ViGEmBus](https://github.com/nefarius/ViGEmBus).
Add it under **Settings, Games, Add game support**, or run:

```powershell
winget install ViGEm.ViGEmBus
```

ViGEmBus is finished rather than maintained: 1.22.0 is its last version.

If a game reads the DualSense itself, or through Steam Input, it may see two pads. Set that game's
controls to **Game, own support** under Settings, and DeckHand stays out of its way.

## Limits

- **Apps running as administrator** ignore the pad, and so do the lock screen and UAC prompts. Windows
  blocks synthetic input there.
- **Unknown fullscreen apps are treated as games.** If the pad stops pointing in one that isn't, hold PS,
  then set its controls under Settings.
- **A game may still see the pad while the deck is open over it.** Pause the game first.

## Building

Needs Rust and the MSVC build tools.

```powershell
cargo test
cargo build --release          # target\release\deckhand.exe, a single file
.\tools\build-installer.ps1    # dist\DeckHand.exe and dist\DeckHand-Setup.exe
```

To release, set the version in `Cargo.toml` and `tauri.conf.json`, then push a tag such as `v0.1.0`.
GitHub builds both files and puts them on the Releases page.

| File | Role |
| --- | --- |
| `src/pad.rs` | DualSense reports: input, lightbar, rumble, adaptive triggers |
| `src/engine.rs` | Turns pad state into actions. No side effects, so it is fully tested |
| `src/gamepad.rs` | The virtual Xbox pad that games see |
| `src/config.rs` | Settings, default buttons, and which profile an app gets |
| `src/host.rs` | Pad thread, foreground watcher, overlay windows |
| `src/shell.rs`, `src/media.rs` | Windows, apps, icons, power; volume, now playing, VLC history |
| `ui/` | The deck, keyboard and notices. Serve the folder and open `deck.html` to work on it with stand-in data |
| `installer/` | The setup window. `--render welcome out.png` draws a screen without installing |
| `icons/logo.svg` | The logo. `tools/make-icon.ps1` turns it into the icons |

Settings live in `%APPDATA%\DeckHand\config.json`. For testing without hands, `DECKHAND_SCRIPT` plays a
scripted pad (see `run_script` in `src/host.rs`) and `DECKHAND_DRY` logs input instead of sending it.

## Licence

[MIT](LICENSE)
