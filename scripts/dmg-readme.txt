Install Brightwork

1. Drag Brightwork onto the Applications folder.
2. Open Terminal and run these two lines:

   xattr -dr com.apple.quarantine /Applications/Brightwork.app
   codesign --force --deep --sign - /Applications/Brightwork.app

   This app is not signed with a paid Apple developer account, so macOS
   says it is "damaged" or blocks it. The first line lifts that block for
   this app only. The second signs it for use on this Mac.
3. Open Brightwork.
4. In System Settings > Privacy & Security > Full Disk Access, turn on
   Brightwork, then reopen it.
