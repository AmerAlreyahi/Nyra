# A page for each service, and what it syncs

Settings › Sources lists the services; each opens a page of its own: connect, test, choose what syncs, see it, start.
Drawing: "Nyra: a page for each service" (approved 2026-12-25). Builds on `immich.md` and `music-servers.md`.

| Criterion | Given / when / then |
|---|---|
| AC-SVC-1 | Sources lists Immich, Navidrome and Jellyfin, each with one line on how it is; a press opens its page, Back and Esc return. |
| AC-SVC-2 | Immich signs in with email and password, or an API key. The password is used once: Nyra makes a key of its own on the server that may do no more than it needs, ends the sign-in, and keeps the key in the system's keyring. The password is in no setting, log or keyring. |
| AC-SVC-3 | Test connection saves nothing, makes no key and syncs nothing. It says who, which version, how much there is and what the account may do; or why not: wrong email or password, no answer, not this kind of server, too old, only a web login. |
| AC-SVC-4 | A server with its own certificate is refused until the user trusts it, shown its SHA-256. From then that certificate and no other is accepted, for everything Nyra asks, films included. A different one later is refused and said. |
| AC-SVC-5 | Nothing appears in the library and nothing is copied before Start. A connection that was not started waits on its page. |
| AC-SVC-6 | Four choices: Just look, Keep copies on this PC, Back up this PC, Both ways. A key that may not upload leaves only the first two. A music server has two: Just listen, Keep copies. |
| AC-SVC-7 | With copies or uploads, Start first shows how many files and bytes go each way, how many are on both sides already, what is deleted (nothing, on a first sync), and the space left. "Not yet" changes nothing. |

## The sync

| Criterion | Given / when / then |
|---|---|
| AC-SYNC-1 | Upload: photos and films of the chosen folders that the server does not have. Compared by content (SHA-1), so another name or date is no new file. |
| AC-SYNC-2 | Download: what is asked for (everything, chosen albums, favourites) and has no copy here, into year/month folders. A file is checked against the server's checksum before it gets its name; a name that is taken gets a number; nothing is ever replaced. |
| AC-SYNC-3 | A photo on both sides shows once: the file here. When that file goes, the server's shows again. |
| AC-SYNC-4 | A delete never travels by default, and what was deleted on one side does not come back from the other. |
| AC-SYNC-5 | With "Delete on one side also on the other" on: the other copy goes to the server's trash, or to the system's trash and Nyra's. Never when a folder or drive is not there, never for a file that changed, and more than 20 at once waits for the user. |
| AC-SYNC-6 | It can be paused, stopped and closed at any moment and goes on from there; a half file never gets a file's name. |
| AC-SYNC-7 | A file that cannot be read or sent is counted, listed, and does not stop the others. A server that stops answering, or a disk with too little room, stops the sync and says so. |
| AC-SYNC-8 | "By itself": when Nyra opens and when photos are added. No polling. Held on a metered connection and in Saver mode, unless switched off. "Only when I press Sync": never by itself. |
| AC-SYNC-9 | Uploads go into an album if asked: one for this PC, or one for each folder. |
| AC-SYNC-10 | A Live Photo is downloaded with its film. |
| AC-SYNC-11 | Disconnecting asks whether the copies stay or go to the system's trash. Files that were here first never go, nor do copies changed since. Nothing changes on the server. |
| AC-SYNC-12 | Hearts: "Save my hearts on the server" off keeps them here. |

Out of scope: uploads to music servers, editing albums, Jellyfin (its page comes with v0.4).
