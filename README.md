# Brightwork

A cleaner for one Mac: yours. It finds what can go, explains it, and removes nothing you have not seen.

**[Download Brightwork.dmg](https://github.com/nishantchowdarychennupati-cmyk/brightwork/raw/downloads/Brightwork.dmg)**
for Macs with Apple silicon (M1 and later) and macOS 13 or later. The repository is private, so you have to be signed
in to GitHub.

## Install

1. Open the DMG and drag Brightwork onto the Applications folder.
2. Open Terminal, paste this line and press Return:

   ```bash
   xattr -dr com.apple.quarantine /Applications/Brightwork.app
   ```

3. Open Brightwork and allow Full Disk Access when it asks.

macOS blocks apps from the internet whose makers do not pay Apple for a developer account. The line lifts that block
for this app and nothing else.

## What it does

| Page | What you find there |
| --- | --- |
| Checkup | One look at everything: what can go, malware, startup items, security, copies, updates |
| Cleanup | Caches, logs, installers, old backups, AI models, developer files, old projects. Each entry says what happens when it goes. "Make room" picks what you would miss least until there is enough |
| Files | Large files, exact copies (remove or merge them), similar pictures, downloads, iCloud files kept on this Mac |
| Space map | Every folder as large as it is, and what has grown since the last scan |
| Applications | Uninstall with everything an app left behind and why it belongs to it, updates, leftovers, plug-ins |
| Protection | Apple's malware rules on demand, startup items, traces, browser extensions, Wi-Fi networks, app permissions, security settings |
| Speed | Memory, battery and SSD health, fixes for certain problems |
| History | What was removed, and a button to put it back |

A small panel in the menu bar shows disk, processor, memory, network and battery. When you drag an app to the Trash,
Brightwork offers to clear up what it left behind.

Nothing leaves your Mac. Only the update check uses the internet: it asks the App Store, the makers of your apps and
Homebrew for the newest versions.

How it decides what may go: [docs/safety.md](docs/safety.md). What it learned from other tools:
[docs/credits.md](docs/credits.md).

## Work on it

| Folder | What is in it |
| --- | --- |
| `engine` | Everything that reads or removes files, in Rust. No window, no web page |
| `app` | The Mac app around it: windows, menu bar, permissions. Uses the web view that is part of macOS |
| `ui` | The pages, in plain HTML, CSS and JavaScript. No build step |

```bash
cargo test -p brightwork-engine
```

```bash
cargo run -p brightwork-engine --example serve -- 7070
```

The second line shows the interface in a browser at <http://127.0.0.1:7070>, with the real engine and a fake Mac.

There are two ways to make the DMG:

- `scripts/bundle.sh` on a Mac. "Build on a Mac" under Actions does it on GitHub's Mac, tests the app there and
  replaces the download. It starts by hand, and once by itself when the repository becomes public. In a private
  repository Macs cost ten times as much as Linux: one build takes about 100 of the 2,000 free minutes each month.
- `scripts/build-on-linux.sh` on Linux. The result is the same app, but Linux cannot try it out.

The download says which of the two made it.
