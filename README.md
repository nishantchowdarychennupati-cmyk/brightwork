# Brightwork

A personal Mac cleanup tool. Everything runs on your Mac: no account and no tracking.
Only the update check goes online: it asks the App Store, Homebrew and each developer's own update server.

## Install

You need [Node.js](https://nodejs.org) 22.12 or newer. In Terminal, inside this folder:

    npm install
    npm run install-app

This builds the app and puts it in `~/Applications`. To try it without installing, use `npm start`.

Then open System Settings > Privacy & Security > Full Disk Access, turn on Brightwork and reopen it.
macOS may also ask for App Management the first time you uninstall an app.
Reinstalling changes the app's signature, so you may have to turn these on again.

## What it removes, and how

- App caches, logs, developer caches and privacy items are deleted for good.
- System-wide caches ask for your password. Apps rebuild caches.
- Emptying the Trash is permanent.
- Everything else moves to the Trash: apps, large files, duplicates, installers, device backups.
- You confirm every removal. Paths are checked again right before removal (`src/core/registry.js`).
- One verified copy of a duplicate always stays.

## Make a DMG

`npm run dmg` builds one in `dist/`.

## Tests

`npm test` checks the scan and removal rules against a fake Mac in a temp folder.
`npm run test:ui` clicks through the app; it needs Playwright (`npm i --no-save playwright`).
