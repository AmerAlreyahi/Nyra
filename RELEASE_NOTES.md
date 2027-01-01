# Nyra 0.1.0, release candidate 2

A test version of Nyra before its first public release. The installers are not signed yet, so Windows asks before it runs, and this version does not update itself.

## Fixed since release candidate 1

- **Closing the small player**, for a video or for music, fades it away whole: picture, glass, text and buttons together.
- **Changing a video's size** (Fit, Fill, Stretch, 100 %) glides from one size to the next.
- **Removing a video from the player:** Move to trash is in its right-click menu and on the Delete key, with Undo.

## New: sorting

- **Sort photos and videos** on Timeline, Videos and in Folders: by date taken, date modified, name, length, size, dimensions, quality, type or folder, each either way.
- **Headings follow the sort**, such as "1 to 16 MB" or "1080p". Each page remembers its own, and an opened photo steps through the same order.
- **Quality** is the detail a photo really holds (its pixels, less what compression took) and a video's lines, such as 4K or 1080p. It doesn't see blur.

## Also fixed before the release

- **Undo list:** it no longer takes the glass away from the info panel, the toolbar and the right-click menu. Its toasts slide out of the pill and back.
- **Turning large photos:** a photo with a side over 2048 pixels, such as a 1:2 picture or a panorama, turns whole.
- **Opening a photo from a folder:** next and previous follow the folder's own order. On Windows that is the open Explorer window's order, groups included, and on Ubuntu the one that Files keeps for the folder.

## New since December 16

- **Servers:** your own Immich server and music server, with a page for each and a choice of what syncs.
- **Films and series** have a page of their own.
- **Links:** open a web video, radio station or YouTube link, and find the links you opened at the top of Videos.
- **Player:** picture settings, a ten-band equaliser, two subtitles at once, sound delay, volume to 200 %, and saving the picture on screen.
- **Hearts for songs**, and a Favorites filter in Music.
- **Turning a photo turns its file**, without quality loss, for JPEG, HEIC and PNG.

The whole list is in `docs/CHANGELOG.md`.

## Install

- **Windows 11:** `Nyra-Setup-x64.exe`. If Windows warns about an unknown publisher, choose More info, then Run anyway.
- **Ubuntu:** `nyra-x86_64.AppImage`. Allow it to run as a program, then open it. On Ubuntu 24.04 it needs two of Ubuntu's own packages: `sudo apt install libfuse2t64 libmpv2` (on 22.04: `libfuse2 libmpv1`).
- **Mac with Apple silicon:** `Nyra-macos-arm64.dmg`.

An older Nyra cannot open a library that this version has updated.
