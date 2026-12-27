# What Brightwork learned, and from whom

Brightwork 3 was written after reading the code of the best open-source Mac tools. It contains none of their code.
What it took is knowledge: where things lie on a Mac, what breaks when they are removed, and which ideas work.

| Project | Licence | What it taught |
| --- | --- | --- |
| [Mole](https://github.com/tw93/Mole) | GPL-3.0 | Which caches hold real work, when a leftover may be called a leftover, why the "Open With" list must not be rebuilt |
| [Pearcleaner](https://github.com/alienator88/Pearcleaner) | Apache-2.0 with Commons Clause | Watching the Trash for apps, finding files by an app's identifiers |
| [Dusty](https://github.com/yagcioglutoprak/dusty) | MIT | Honest sizes for storage that files share, setting caches aside so a clean can be undone, making room by what is missed least |
| [Mac Sai](https://github.com/iliyami/MacSai) | BSD-3-Clause | Merging copies instead of deleting them, using Apple's own malware data |
| [PureMac](https://github.com/momenbasel/PureMac) | MIT | No alarm, no made-up numbers, a security overview |
| [MangoDisk](https://github.com/harry0703/MangoDisk) | GPL-3.0 | Showing what grew since the last scan |
| [Peel](https://github.com/TuguiDragos/Peel) | GPL-3.0 | Saying for every leftover why it is one, and how sure that is |
| [Fresher](https://github.com/AlexSergey/fresher) | MIT or Apache-2.0 | Plan first, then confirm exactly that plan |
| [Cleanzo](https://github.com/echoVic/cleanzo) | MIT | Cleaning towards a goal, update feeds of Electron apps |
| [duh](https://github.com/cheapsteak/duh) | MIT | Reading a whole disk quickly |
| [MacSweep](https://github.com/nihal4/macsweep) | MIT | Reaching the wear report of the built-in SSD from Rust (see below) |
| [Latest](https://github.com/mangerlahn/Latest) | GPL-3.0 | Where apps publish their newest version |
| [czkawka](https://github.com/qarmin/czkawka) | MIT (core) | Comparing pictures by what they look like |
| [kondo](https://github.com/tbillington/kondo) | MIT | Recognising build folders by the file next to them |
| [KnockKnock](https://github.com/objective-see/KnockKnock) | GPL-3.0 | Where programs hide so that they start by themselves |
| [Stats](https://github.com/exelban/stats), [Burrow](https://github.com/caezium/burrow), [Kudu](https://github.com/AdventDevInc/kudu), [mac-cleanup-py](https://github.com/mac-cleanup/mac-cleanup-py) | MIT, MIT, MIT, Apache-2.0 | What people expect from such a tool |

CleanMyMac is a trademark of MacPaw. Brightwork is not related to it. Its name, drawings, colours and texts are its own.

## The wear report

`engine/src/mac.rs` reads the SSD's own log through a macOS plug-in. The order of its functions is documented by
[smartmontools](https://www.smartmontools.org), and MacSweep showed how to call it from Rust:

> MIT License. Copyright (c) 2026 S. M. Nihal Ahmed
>
> Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated
> documentation files (the "Software"), to deal in the Software without restriction, including without limitation the
> rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit
> persons to whom the Software is furnished to do so, subject to the following conditions: The above copyright notice
> and this permission notice shall be included in all copies or substantial portions of the Software.
>
> THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE
> WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR
> COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR
> OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.

## Built with

[Tauri](https://tauri.app) (MIT or Apache-2.0) for the window, [boreal](https://github.com/vthib/boreal) (MIT or
Apache-2.0) for the malware rules, [BLAKE3](https://github.com/BLAKE3-team/BLAKE3) (CC0, Apache-2.0) to compare files,
[objc2](https://github.com/madsmtm/objc2) (Zlib, Apache-2.0 or MIT) to talk to macOS, and
[serde](https://serde.rs) and [plist](https://github.com/ebarnard/rust-plist) (MIT or Apache-2.0) to read settings.
`cargo tree` lists the rest.

The malware rules are Apple's. Brightwork reads the copy that is on every Mac and does not contain it.
