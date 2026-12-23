<p align="center">
  <img src="docs/hero.png" width="100%" alt="DeckHand: your Windows PC, from the sofa, with a DualSense. The deck on a screen, with the pad in front of it.">
</p>

<p align="center">
  <a href="https://github.com/dumb0ctopus/deckhand/releases/latest/download/DeckHand-Setup.exe"><img src="docs/download.png" width="300" alt="Download for Windows"></a>
</p>

<p align="center">
  Free and open source, for Windows 11. Works over Bluetooth and USB.<br>
  <a href="#get-started">Get started</a> ·
  <a href="#the-buttons">The buttons</a> ·
  <a href="#it-changes-with-what-youre-doing">Modes</a> ·
  <a href="#questions">Questions</a> ·
  <a href="#build-it-yourself">Build it</a>
</p>

DeckHand turns your PS5 pad into everything you need to use a PC from across the room: a mouse, a keyboard
and a full-screen launcher. It waits quietly in the background, and wakes up when the pad connects.

- **Point like you're at a desk.** Use the stick, the touchpad, or tilt the pad and aim.
- **Press PS for everything else.** Open windows, apps, volume, films you haven't finished, and sleep.
- **Type without getting up.** A big on-screen keyboard, made for a pad.
- **Never switch modes yourself.** The buttons change to suit your browser, your film or your game.

## Get started

1. **[Download DeckHand-Setup.exe](https://github.com/dumb0ctopus/deckhand/releases/latest/download/DeckHand-Setup.exe)** and open it. If you play games, tick **Add game support**.
2. **Connect your pad.** Plug it in, or hold **Create** and **PS** until the light flashes, then add it under
   Windows' Bluetooth settings.
3. **Press PS.** That's the deck. You're driving.

<p align="center"><img src="docs/setup.png" width="70%" alt="The setup window, with choices to start with Windows, add a desktop shortcut and add game support"></p>

> [!NOTE]
> DeckHand isn't signed yet, so Windows may say it protected your PC. Choose **More info**, then
> **Run anyway**.

Don't want to install anything? [DeckHand.exe](https://github.com/dumb0ctopus/deckhand/releases/latest/download/DeckHand.exe) is the whole app in one file.

## The buttons

<p align="center"><img src="docs/buttons.png" width="100%" alt="A map of the pad's buttons. The same information is in the list below."></p>

<details>
<summary><b>The same as a list, with a few extras</b></summary>
<br>

| Button | What it does |
| --- | --- |
| **PS** | Opens or closes the deck |
| **PS, held** | Pauses DeckHand. Hold again to carry on. In a game, opens the deck |
| **Left stick or touchpad** | Moves the pointer |
| **Cross, R2, or tap the touchpad** | Clicks. Hold to drag |
| **Square, or a two-finger tap** | Right-clicks |
| **Circle** | Escape. Goes back in a browser |
| **Triangle** | On-screen keyboard |
| **Right stick, or two fingers** | Scrolls. Pinch to zoom |
| **Right stick, pressed** | Enter |
| **L2, held** | Aims the pointer by tilting the pad |
| **L1 and R1** | Previous and next window, or tab in a browser |
| **D-pad** | Arrow keys |
| **Options** | Start menu |
| **Create** | Screenshot |
| **Create, held** | More shortcuts: copy, paste, undo, snap, virtual desktops, zoom, close |

</details>

## It changes with what you're doing

The light on the pad tells you which set of buttons is on.

<p align="center"><img src="docs/modes.png" width="100%" alt="Blue for the desktop, green for browsers, orange for films and pink for games"></p>

- **Films** covers VLC, mpv and MPC, and fullscreen video in a browser. In the players, squeeze L2 or R2
  harder to go faster.
- **The taskbar always works.** Point at it and the buttons click, whatever is playing.

## Make it yours

Every button can be changed, for each set, in the deck under **Controls**. Pointer speed, vibration and the
rest are under **Settings**.

<p align="center"><img src="docs/controls.png" width="100%" alt="The Controls screen: a picture of the pad beside a list of its buttons and what each one does"></p>

And when you need words, press **Triangle**.

<p align="center"><img src="docs/keyboard.png" width="85%" alt="The on-screen keyboard"></p>

## Questions

<details>
<summary><b>I can't find DeckHand in Start or on the taskbar</b></summary>
<br>

The installer adds it to Start, so search for it there. **DeckHand.exe** on its own doesn't. While it runs it has a
taskbar button that opens the deck, and an icon by the clock, which Windows may hide behind the **^** arrow. You
can turn the button off under **Settings**.

</details>

<details>
<summary><b>The pointer is too fast, or too slow</b></summary>
<br>

Press **PS**, go to **Settings** with **R1**, and change **Stick pointer speed**. The touchpad, tilting and
scrolling have their own speeds there too.

</details>

<details>
<summary><b>The pad does nothing in my game</b></summary>
<br>

Press **PS** and look under **Settings, Games**. If it says **Add game support**, choose it, and answer the
Windows prompt with a mouse or keyboard. Start the game after the pad is connected.

</details>

<details>
<summary><b>The pad stopped pointing in an app that isn't a game</b></summary>
<br>

DeckHand takes fullscreen apps it doesn't know for games. Hold **PS**, go to **Settings**, and pick another
set of controls for that app. It remembers.

</details>

<details>
<summary><b>The pad does nothing in Task Manager</b></summary>
<br>

Task Manager runs as administrator, and Windows keeps ordinary apps from controlling the ones that do. Press
**PS**, go to **Settings**, and turn on **Control administrator apps**. Windows asks for permission, so have a
mouse or keyboard at hand. It stays on until DeckHand closes.

Permission prompts and the lock screen always need a mouse or keyboard.

</details>

<details>
<summary><b>My game reacts while the deck is open</b></summary>
<br>

Some games keep listening to the pad behind the deck. Pause the game first.

</details>

<details>
<summary><b>How do I remove it?</b></summary>
<br>

Windows Settings, Apps, DeckHand, Uninstall. It asks whether to delete your settings as well.

</details>

## Build it yourself

You need Rust and the MSVC build tools.

```powershell
cargo test
cargo build --release          # target\release\deckhand.exe
.\tools\build-installer.ps1    # dist\DeckHand.exe and dist\DeckHand-Setup.exe
```

<details>
<summary><b>Where things are</b></summary>
<br>

| Path | What's there |
| --- | --- |
| `src/pad.rs` | Talks to the pad: input, light, vibration, triggers |
| `src/engine.rs` | Decides what each press does. No side effects, so it is well tested |
| `src/gamepad.rs` | Game support |
| `src/config.rs` | Settings, default buttons, and which set an app gets |
| `src/host.rs` | The pad's thread, the watcher for the app in front, the overlay windows |
| `src/rights.rs` | Running as administrator, and back |
| `src/taskbar.rs` | The taskbar button |
| `src/shell.rs`, `src/media.rs` | Windows, apps, icons and power; volume, music and films |
| `ui/` | The deck, keyboard and notices. Serve the folder and open `deck.html` to work on it with stand-in data |
| `installer/` | The setup window. `--render welcome out.png` draws a screen without installing |
| `icons/logo.svg` | The logo. `tools/make-icon.ps1` turns it into the icons |

Settings are kept in `%APPDATA%\DeckHand\config.json`. To test without a pad, `DECKHAND_SCRIPT` plays a
scripted one (see `run_script` in `src/host.rs`) and `DECKHAND_DRY` logs input instead of sending it.

</details>

<details>
<summary><b>Making a release</b></summary>
<br>

Set the version in `Cargo.toml` and `tauri.conf.json`, write `.github/releases/v1.2.3.md`, then push the tag
`v1.2.3`. GitHub tests it, builds both files and publishes them.

</details>

## Licence

[MIT](LICENSE). DeckHand isn't made or endorsed by Sony. The apps and films in the pictures are made up.
