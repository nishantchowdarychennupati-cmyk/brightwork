# How Brightwork decides what may go

The interface can never name a file to delete. It works in three steps:

1. **A scan** finds things and gives each one a number.
2. **A plan**: you tick numbers. The engine checks every item and answers with exactly what would happen: how many
   items, how many bytes, what is deleted, what moves to the Trash, and what stays and why.
3. **You confirm that plan.** It runs once, and only if the numbers you saw still match. Every item is checked again
   right before it goes.

## What each kind of removal does

| | What happens | Way back |
| --- | --- | --- |
| Caches, logs, temporary files, the Trash itself | Set aside, then deleted | Undo for one minute (or longer, see Settings) |
| Everything else | Moves to the Trash | "Put back" in History, or Finder |
| System folders | Moves to the Trash after you typed your password | "Put back" in History, except helpers that run as administrator |
| Copies you merge | The file stays. Its contents are stored once | Not needed: change one copy and it gets its own storage again |
| iCloud downloads | The local copy goes, the file stays in iCloud | Open it |

Undo brings back the whole clean, also what the same clean moved to the Trash. If something newer is in the way, it stays
in the Trash and in History, and Brightwork says so.

## What never goes

`engine/src/guard.rs` is the only place that decides. It refuses:

- anything of macOS, and files whose name starts with `com.apple.` in system folders
- keychains, passwords, Mail, Messages, Safari (except the history you choose), Photos, Calendar, Notes, iCloud Drive
- your home folder's own folders, such as Documents or Library, and `.ssh`, `.gnupg`, `.aws` and their like
- photo, music and video libraries, and every folder that contains one
- work that apps keep in their cache folders: local history of code editors, unfinished uploads, recovered documents
- caches of security software, which would raise an alarm
- folders with another disk inside, and links that lead somewhere else
- everything under "Leave these alone" in Settings

A cache whose app is open stays. If macOS does not say whether an app is open, Brightwork treats it as open.

## It tests itself first

What macOS answers can change with a new version. So at every start Brightwork tries out on its own small files that it
reads folders correctly, sees open apps and files in use, refuses important places, and can undo a clean and put
something back from the Trash. If one of these checks fails, every scan still works and **nothing can be removed**.
Settings shows the result. The code is in `engine/src/selftest.rs`.

## Tests

- `cargo test -p brightwork-engine` builds a small fake Mac in a temporary folder and cleans it: caches, apps with
  leftovers, copies, projects, startup items, forged history files, links that point elsewhere.
- `node tests/ui/walk.mjs` clicks through every page with the real engine and the fake Mac, and checks on disk what
  was removed, undone and put back.
- On a real Mac, `engine/tests/real_mac.rs` checks what only macOS can answer, and `Brightwork --check` runs every
  scan without removing anything.
