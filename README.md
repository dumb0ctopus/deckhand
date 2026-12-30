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
- **Type without getting up.** Click in a text box and a keyboard made for a pad opens. It finishes your words and
  guesses the next one.
- **Or just talk.** On the keyboard, press **Mute** and say it. Your own PC writes it down, even with no internet.
- **Copy, paste, undo.** Hold **Create**, flick the right stick, let go.
- **Never switch modes yourself.** The buttons change to suit your browser, your film or your game.

## Get started

**Works with the PS5 pad (DualSense), over Bluetooth or a cable.** Other pads don't work yet. Got an Xbox or PS4 pad
and want to add it? Pull requests are welcome, and [`src/pad.rs`](src/pad.rs) is the place to start.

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
| **Circle** | Goes back: closes the menu, or returns to the last page or folder |
| **Triangle** | On-screen keyboard. Clicking in a text box opens it too |
| **Right stick, or two fingers** | Scrolls. Pinch to zoom |
| **Right stick, pressed** | Enter |
| **L2, held** | Aims the pointer by tilting the pad |
| **L1 and R1** | Previous and next window, or tab in a browser |
| **D-pad** | Arrow keys |
| **Options** | Start menu |
| **Create, held** | The quick wheel. Point the right stick at something and let go |
| **Create** | The same wheel, but it stays open. Pick with the D-pad and Cross |
| **Create and Mute** | Opens the keyboard and starts listening |
| **Create with another button** | Shortcuts: copy, paste, undo, snap, virtual desktops, zoom, close |

</details>

## Copy, paste and the rest

<p align="center"><img src="docs/wheel.png" width="100%" alt="On the left, selected text with a small bar under it: Triangle to copy, Square to cut. On the right, the quick wheel with Paste picked and a preview of what it will paste."></p>

- **Select some text** by holding Cross and dragging, or by double-clicking a word. **Triangle** copies it. In a
  browser, **Square** searches for it.
- **Hold Create** for the wheel: copy, paste, undo, screenshot and more. Before you let go, it shows what will be
  pasted. In browsers and films it has things for those instead.

## It changes with what you're doing

The light on the pad tells you which set of buttons is on.

<p align="center"><img src="docs/modes.png" width="100%" alt="Blue for the desktop, green for browsers, orange for films and pink for games"></p>

- **Films** covers VLC, mpv and MPC, and fullscreen video in a browser. In the players, squeeze L2 or R2
  harder to go faster.
- **The taskbar always works.** Point at it and the buttons click, whatever is playing.

## Type, or just talk

<p align="center"><img src="docs/keyboard.png" width="85%" alt="The on-screen keyboard. Above the letters are a Speak button, three suggested words and an emoji."></p>

- **Click in a text box**, or press **Triangle**, and the keyboard opens. Hold **L2** for capitals.
- **Options** takes the first word it suggests. It learns the words you use, on your PC only and never from
  password boxes. You can turn that off, or make it forget.
- Press **Create** for emojis, and again for letters. **L1** and **R1** turn the pages, and **L2** changes the skin
  tone. It also suggests one when you type a word that has its own, like "pizza".
- It's dark. If you'd rather have it light when Windows is, turn on **Keyboard matches Windows' theme** in **Settings**.
- With the keyboard open, **Mute** starts voice typing, and stops it. Or hold it while you speak. You can also
  say "scratch that", "new line", "send it" and "stop listening".
- Plug an earpiece into the pad and it listens through that, and plays your PC's sound in it. Without one it uses your PC's headset, or the pad itself
  if there isn't one. You can choose under **Settings**, **Voice**.
- Want calls, voice notes and other apps to hear you through the pad too? See
  [below](#questions).

The first time, DeckHand offers to download the voice that suits your PC. After that it works offline and nothing
you say leaves the PC. You can pick another under **Settings**, **Voice**.

| Voice | Good for | Download | Licence |
| --- | --- | --- | --- |
| [Nemotron, English](https://huggingface.co/nvidia/nemotron-speech-streaming-en-0.6b) by NVIDIA | Stronger PCs. The most accurate, and words appear as you say them | 451 MB | [NVIDIA Open Model License](https://www.nvidia.com/en-us/agreements/enterprise-software/nvidia-open-model-license/) |
| [Nemotron, global](https://huggingface.co/nvidia/nemotron-3.5-asr-streaming-0.6b) by NVIDIA | Stronger PCs, in 32 languages. It works out which one you speak | 462 MB | [OpenMDW 1.1](https://openmdw.ai/license/1-1/) |
| [Parakeet, small](https://huggingface.co/nvidia/parakeet-tdt_ctc-110m) by NVIDIA | Any PC, in English | 111 MB | [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) |
| [Moonshine, small](https://github.com/moonshine-ai/moonshine) | Any PC, in English. Writes numbers as digits | 114 MB | MIT |
| Windows voice typing | No download, but what you say goes to Microsoft | None | Part of Windows |

## Make it yours

Every button can be changed, for each set, in the deck under **Controls**. Pointer speed, vibration and the
rest are under **Settings**.

<p align="center"><img src="docs/controls.png" width="100%" alt="The Controls screen: a picture of the pad beside a list of its buttons and what each one does"></p>

## Questions

<details>
<summary><b>Can calls and other apps hear me through the pad?</b></summary>
<br>

On a USB cable they already can. Over Bluetooth, Windows doesn't know that the pad has a microphone, so it takes a
driver. In the deck, go to **Settings**, **Voice**, **Mic for other apps**, press Cross, and say yes when Windows
asks for permission. DeckHand does the rest, and tells you if the PC has to be restarted.

From then on the pad is your PC's microphone while it is connected, and the one you had comes back afterwards. The
pad only listens while an app does, and the light on its Mute button is on meanwhile. If an app doesn't hear you,
choose **CABLE Output** as its microphone.

The driver is **VB-CABLE**, by VB-Audio: [www.vb-cable.com](https://www.vb-cable.com). It is donationware, and all
participations are welcome. DeckHand downloads it from them when you ask for it, and doesn't change it. It stays if
you remove DeckHand; remove it in Windows Settings, under Apps.

</details>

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

Press **PS**, go to **Settings** with **R1**, and change **Pointer speed**. The touchpad, tilting and
scrolling have their own speeds there too.

</details>

<details>
<summary><b>The keyboard opens when I don't want it</b></summary>
<br>

Press **PS**, go to **Settings**, and turn off **Open the keyboard by itself**. Triangle still opens it.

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
| `src/text.rs` | Text boxes and the clipboard |
| `src/words.rs` | Suggested words, and the ones it learns |
| `src/repair.rs` | Puts right the words voice typing got wrong, going by what you type and correct |
| `src/voice.rs`, `src/dictation.rs` | Voice typing: the models, the microphone and listening; then spoken words into typed ones |
| `src/padmic.rs`, `src/padsound.rs` | The pad's microphone, and an earpiece plugged into it, over Bluetooth |
| `src/cable.rs`, `src/driver.rs` | The pad's microphone in other apps, and adding VB-CABLE for it |
| `src/rights.rs`, `src/startup.rs` | Running as administrator, and back; starting with Windows |
| `src/taskbar.rs` | The taskbar button |
| `src/shell.rs`, `src/media.rs` | Windows, apps, icons and power; volume, music and films |
| `ui/` | The deck, keyboard, wheel and notices. Serve the folder and open `deck.html` to work on it with stand-in data |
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

[MIT](LICENSE). The voices are downloaded separately and have licences of their own, listed
[above](#type-or-just-talk). They run on [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) (Apache 2.0) and
[ONNX Runtime](https://github.com/microsoft/onnxruntime) (MIT). Sound from the pad's microphone is unpacked by
[opus-rs](https://github.com/restsend/opus-rs) (BSD 3-Clause).
