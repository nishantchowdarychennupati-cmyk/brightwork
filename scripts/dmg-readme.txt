Brightwork

1. Drag Brightwork onto the Applications folder.
2. Open Terminal, paste this line and press Return:

   xattr -dr com.apple.quarantine /Applications/Brightwork.app

3. Open Brightwork.

Why the second step? macOS blocks apps from the internet whose makers do not
pay Apple for a developer account. This one is only made for you. The line
lifts the block for this app and nothing else.

You can also open Brightwork, let macOS block it, and then choose
"Open Anyway" in System Settings, Privacy & Security, near the bottom.
