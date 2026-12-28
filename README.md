# Brightwork 3.0.0

**[Download Brightwork.dmg](https://github.com/nishantchowdarychennupati-cmyk/brightwork/raw/downloads/Brightwork.dmg)** for Macs with Apple silicon and macOS 13 or later.
The same app is also there [as a ZIP](https://github.com/nishantchowdarychennupati-cmyk/brightwork/raw/downloads/Brightwork.zip).

## Install

1. If an older Brightwork is open, quit it.
2. Open the DMG and drag Brightwork onto the Applications folder.
3. Open Terminal, paste this line and press Return:

   ```bash
   xattr -dr com.apple.quarantine /Applications/Brightwork.app
   ```

4. Open Brightwork.

macOS blocks apps from the internet whose makers do not pay Apple for a developer account. The line lifts that block for
this app and nothing else.

## Where it comes from

Built and tested on a Mac by GitHub, from commit 2f2f16c30d1b5847d6217d8e9a4b7ddd07f8dfc7. The folder "report" shows the tests and pictures.

| File | SHA-256 |
| --- | --- |
| Brightwork.dmg | `bcf637b371531b69905d0b154e25073701aace44b1111f8a7293bafaffa4446a` |
| Brightwork.zip | `4e353384e9015900078eb5b13d7abfa2f966fc6ec556f5c7f9941f7a24938607` |
