# Immich (v0.2)

Connect your own Immich server: its photos and films appear among the local ones, marked with a small server sign.
Decision: ADR 0031. Immich 2.0 or newer. Test server: `scripts/servers/immich/`.

| Criterion | Given / when / then |
|---|---|
| AC-IMM-1 | Off by default: with no server connected, no request is ever made. |
| AC-IMM-2 | Settings › Sources › Immich asks for the address and a sign-in (`service-pages.md`). "Test connection" asks the server once and says its version and how many items, or what is wrong: wrong key, not reachable, not an Immich server, too old. An address without a scheme gets one. |
| AC-IMM-3 | Connect saves the source. The key is only in the system's keyring: not in the settings, the catalog, the logs or an address. Disconnect removes the key, the items and their pictures from this computer; nothing on the server changes. |
| AC-IMM-4 | An `http://` address outside this computer and the home network warns that the key is sent unencrypted. |
| AC-IMM-5 | First sync, after Start: items come in pages, newest first, on their own thread; the Timeline fills as they come; the title bar shows progress and it can be stopped. |
| AC-IMM-6 | Later syncs ask only for what changed; what is gone, archived or in the server's trash leaves the views. |
| AC-IMM-7 | Thumbnails are the server's own, only for what is on screen, kept on disk; a second visit asks for nothing. |
| AC-IMM-8 | A photo opens with the server's preview, the original comes when zoomed past it, or at once when the server has no preview (a file it can't read) or the picture moves; a film streams, the key in a header. |
| AC-IMM-9 | The heart is sent to the server and changes here once the server agrees; a failure says so and changes nothing. |
| AC-IMM-10 | Server not reachable: its items stay, a photo already seen opens, another says the server can't be reached; nothing retries by itself. |
| AC-IMM-11 | From the views nothing else is written (a sync the user set up uploads and trashes, `service-pages.md`): rename, delete, rotate, tags and face search are not offered for server items. |
| AC-IMM-12 | The local library is as fast as before; 100,000 server items: Timeline query within PLAN's budget. |
