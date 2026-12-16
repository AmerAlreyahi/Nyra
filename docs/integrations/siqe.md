# SIQE integration: `lucidra-ext-siqe` (Lucidra side of the contract)

- Status: **plan**, accepted by the owner 2026-12-06. Code lands in PLAN.md §8 Phase 6 (extensions).
- Server side of the same contract: SIQE repository, `docs/plan/ai-focus.md` §5 (API v1) and
  ADR 0014. If the two documents disagree, fix both in the same pair of PRs.
- Lucidra rules that shape this page: PLAN.md §0 (AI not in the core; the core works 100 %
  without AI or network), AGENTS.md rules 4 (no network unless the user enables it; every network
  feature has a Settings switch, off by default), 5 (secrets only in the OS keyring), 6 (originals
  never overwritten), and "Performance is the first rule" (nothing on the UI thread, no idle work).

## 1. What it is

SIQE is the owner's self-hosted AI server (Python, PyTorch, ONNX Runtime): upscale, denoise,
deblur, colorize, erase objects, remove backgrounds, restore faces, the user's own ONNX and
Forge-trained models, and CLIP embeddings, tags and face detection. It runs on the same machine,
a home server, or a VPS reached over Tailscale.

Lucidra never links SIQE code and never speaks HTTP to it from the app process. The chain is:

```text
Lucidra (host)  ──JSON-RPC 2.0 over stdio──▶  lucidra-ext-siqe (separate executable)  ──HTTPS / localhost HTTP──▶  SIQE /api/v1
```

`lucidra-ext-siqe` is the PLAN.md §8 Phase 6 reference extension 2: its own repository, its own
binary, a `manifest.toml`, installed under `data/extensions/siqe/`. If it crashes, Lucidra shows an
error card and keeps running (Phase 6 exit gate).

### Capability mapping

| Phase 6 capability | SIQE v1 | Notes |
|---|---|---|
| `image.enhance` | tasks `upscale`, `denoise`, `deblur`, `colorize`, `face_restore` | `POST /api/v1/jobs` |
| `image.edit` | tasks `erase` (image + mask), `background` | mask is a PNG file |
| `index.embed` | `POST /api/v1/embeddings/image`, `…/text` | later, §8 |
| `index.faces` | `POST /api/v1/analyze` with `faces` | detection only; SIQE has no face recognition model |
| `image.generate` | none yet | SIQE's model packages are parked until after its S3 |
| `video.process` | none | |

The extension reports to Lucidra only the capabilities the connected server actually has
(from `GET /api/v1/capabilities`), so the "Enhance…" menu never offers something that would fail.

## 2. Manifest (sketch)

```toml
id = "siqe"
name = "SIQE AI server"
version = "0.1.0"
license = "GPL-3.0-or-later"
min_lucidra = "0.6.0"
capabilities = ["image.enhance", "image.edit", "index.embed", "index.faces"]

[entry]
windows = "lucidra-ext-siqe.exe"
linux = "lucidra-ext-siqe"
macos = "lucidra-ext-siqe"

[permissions]
network = "user-configured-host"   # only the server URL the user typed; nothing else
gpu = false                        # the GPU work happens on the server
filesystem = "job-temp"            # per-job temp folder; reads the files Lucidra passes in
```

## 3. Discovery and settings

**No automatic discovery.** Lucidra does not scan the LAN or use mDNS for SIQE: that would be a
network call the user did not trigger. The user types the server address.

**Settings › AI server** — a page in the Library group next to Sources (Settings layout per ADR
0007), same row style as Sources. Everything is **off by default**.

| Row | Control | Notes |
|---|---|---|
| Use an AI server | switch, **off** | Off: the extension is never started and no AI action appears. |
| Server address | text field | e.g. `http://127.0.0.1:8080` or `https://siqe.tailnet-name.ts.net`. Plain `http://` to anything but loopback shows a warning ("Your key is sent unencrypted; use Tailscale or HTTPS"). |
| API key | secret field | Paste once; saved to the OS keyring; the field then shows "Saved in your keyring" with Replace and Remove. Never displayed again. |
| Connection | status line + Test connection button | Calls `GET /api/v1/health` then `GET /api/v1/capabilities`; shows server version, GPU name and VRAM, and the installed tasks. Nothing is contacted until the user presses it or uses an AI action. |
| How files reach the server | segmented: Upload / Shared folder | Shared folder appears only when the server lists `path_roots`; the user maps a Lucidra library folder to a root id (e.g. `D:\Photos` → `photos`). |
| Ask before uploading more than | dropdown: 50 MB / 200 MB / 1 GB / always ask | Shown because a VPS upload crosses the internet. |
| Smart search with AI | switch, **off** (disabled until §8 ships) | Separate switch because it sends thumbnails of the whole library. |
| Keep results | dropdown: Next to the original / In Lucidra's versions folder | §6. |

**Keyring.** The host owns the secret: service `lucidra`, account `ext.siqe:<server address>`
(`keyring` crate, as Phase 5 sources). When it starts the extension, the host passes the key in
the `initialize` request over the stdio pipe: never on the command line, in an environment variable,
in `settings.toml`, in logs or in crash reports. The extension keeps it in memory only. Removing
the key or turning the switch off deletes the keyring entry (Remove) or just stops the extension
(switch off).

## 4. Lifecycle (no idle cost)

- The extension process starts on the **first** AI action of a session (lazy), not at Lucidra
  start-up: no effect on the ≤ 300 ms cold-start budget.
- It exits after 5 minutes without jobs. With no jobs it holds no timers and no open connections.
- Host ↔ extension messages (PLAN.md §8 Phase 6): `initialize {server, key, client_version}` →
  `capabilities` → `run(job)` → `progress` notifications → `result` → `cancel(job_id)` →
  `shutdown`. Large data moves as file paths in the per-job temp folder, never base64.

## 5. "Enhance…" in the viewer

1. The viewer's overflow menu and context menu show **Enhance…** (and **Erase objects…**,
   **Remove background…**) only when the AI server is on and its cached capabilities include the
   task. With the server unreachable the items stay visible but disabled, with the reason.
2. The dialog lists the server's tasks and models (default model preselected), the parameters the
   server declares, and a **plan** from `POST /api/v1/jobs` with `dry_run: true`: result size,
   device (GPU name or CPU), estimated time, disk. The plan request is the first network call and
   is made only when the dialog opens.
3. **Run** submits with `priority: "interactive"` and an `Idempotency-Key` that Lucidra generates
   and stores with the pending job, so a retry after a crash never starts a second job.
4. Input: if a shared folder covers the file, the job references `{root, rel}` and nothing is
   uploaded. Otherwise the extension computes the file's SHA-256 while reading it on its own thread,
   asks `HEAD /api/v1/inputs/sha256:…`, and uploads only if the server lacks it. (Lucidra's own
   identity is BLAKE3; SHA-256 is computed only for SIQE, in the extension.)
5. Erase: the dialog has a brush layer; the mask is written as a PNG into the job folder.

## 6. Results: new versions, never overwrite

- The extension downloads each output into the job's temp folder (resumable with `Range`),
  verifies its SHA-256, then hands the path to the host.
- The host saves it as a **new file** and a **new version** of the original (PLAN.md Phase 6:
  version stack, grouped with the original). Default place: next to the original as
  `<name>.siqe-<task>[-x<scale>].<ext>` (e.g. `IMG_2231.siqe-upscale-x4.png`); if that name exists,
  `-2`, `-3`… is appended. If the folder is read-only (a NAS share, a remote source) or the user
  chose it, the file goes to Lucidra's versions folder under the data dir.
- The original is never opened for writing. The write is temp file + rename in the same folder.
- Provenance from the job (`task`, `model`, `model_version`, `params`, `device`, `seconds`,
  `fallbacks`, `siqe_version`) is stored with the version in the library DB (and written to an
  XMP sidecar when Lucidra writes sidecars), and appended to `change_log` like every library
  change.
- Once saved, the extension sends `DELETE /api/v1/jobs/{id}` so the server forgets the files.
- Library schema impact (Phase 6 task): a `versions` relation between assets
  (`version_of`, `kind = "ai"`, `provenance` JSON). Not designed here; it goes in the Phase 6 ADR.

## 7. Progress, cancellation, offline

**Progress.** A non-modal chip on the viewer ("Upscaling ×4 · 42 % · ~1 min") and a row in the
activity list; both update from extension `progress` notifications. The extension opens **one**
Server-Sent Events stream (`GET /api/v1/events?jobs=…`) while it has active jobs and closes it when
none remain. Only if SSE fails does it poll `GET /api/v1/jobs/{id}`, starting at 1 s, doubling to the
server's `Retry-After` or 10 s, and stopping when no job is active. No busy polling, ever. Progress
updates reach the UI at most 4 times a second.

**Cancellation.** Cancel on the chip → host sends `cancel` → extension `POST /api/v1/jobs/{id}/cancel`.
The chip shows "Cancelling…" until the server reports `cancelled` (target ≤ 2 s). If the server is
unreachable, the job is marked cancelled locally and the cancel is sent on the next contact.
Closing the image does not cancel; quitting Lucidra asks whether to keep jobs running on the
server (default: keep, results are fetched next time).

**Server down or unreachable.**

| State | What the user sees | What Lucidra does |
|---|---|---|
| Off | No AI actions | Nothing; the extension is never started |
| Unreachable (connect error, timeout) | AI actions disabled with "AI server not reachable at …" and a Retry button | No background retries unless jobs are pending |
| Key rejected (`401`/`403`) | "The AI server refused the key" + link to Settings › AI server | Stops; no retries |
| Incompatible (`api_versions` lacks `v1`) | "This SIQE version is too old/new for Lucidra x.y" | Stops |
| Busy (`503`/`429` with `Retry-After`) | Job stays "Queued on server" | Waits `Retry-After` |
| Lost mid-job | Chip shows "Reconnecting…" | Reconnect with backoff 2 s → 60 s while the job is pending; on reconnect, `GET /api/v1/jobs?client_ref=…` reconciles; results not fetched within the server's retention (7 days by default) are reported as expired |

Errors use SIQE's `code`, `title` and `fix` (RFC 9457); Lucidra shows `title` and `fix`, never the
raw `detail` of an unknown error. Nothing in this path can block the UI thread or Lucidra's core.

## 8. Semantic search (later, after Enhance works)

- When **Smart search with AI** is on, the library indexer queues thumbnails (the 256/384 px cache,
  never originals) to the extension in batches of up to 64 at low priority, only while the app is
  idle, and stops when it is turned off. Vectors come back with `model_version`.
- Lucidra stores vectors in its own SQLite DB (`embeddings(asset_id, model_version, vec BLOB f16)`)
  and ranks locally: the query text is embedded by the server (`POST /api/v1/embeddings/text`),
  then a SIMD dot product over the stored vectors on a worker thread. Vectors are memory-mapped or
  loaded only when the user runs an AI search, so the idle-RAM budget is untouched (100k × 512 ×
  f16 = 100 MB; measure, and quantise to int8 if needed). Changing model version re-embeds in the
  background.
- The query language (PLAN.md §7) gets an AI term, e.g. `like:"mountain lake at sunrise"`, that
  combines with metadata filters; without a reachable server the term reports "AI search needs the
  AI server" instead of silently returning nothing.
- Auto-tags from `analyze` are stored as tags with `source = ai`, shown separately and removable;
  face boxes are stored for a future People view (grouping by person needs a recognition model
  SIQE does not have).

## 9. Budgets and tests

- AI off: zero cost (no process, no thread, no network). AI on and idle: zero cost (extension not
  running or holding no timers).
- No change to cold start, next-image or idle budgets (PLAN.md §2); verified by the perf harness
  with the extension enabled.
- CI: SIQE ships a fake-model test mode (`SIQE_FAKE_MODELS=1`, SIQE plan S5) that the extension's
  CI runs in a container to test submit, progress, cancel, server-down and key-rejected paths
  without weights or a GPU.
- Manual test script for the owner (Windows 11, Ubuntu): enhance a 24 MP JPEG on a localhost SIQE,
  cancel one, stop the server mid-job, revoke the key, and check the result sits next to the
  original with the original's bytes unchanged.

## 10. Open questions (for the Phase 6 ADR)

1. Default place for results: next to the original (visible in other apps, but writes into the
   user's folders) or Lucidra's versions folder (invisible outside Lucidra)?
2. Settings placement: Library group next to Sources (proposed) or an "Extensions" page per
   extension?
3. Should the host or the extension own the keyring entry? Proposed: the host, passing the key over
   stdio, so extensions never get keyring access.
4. Semantic search vectors: f16 in SQLite vs a separate memory-mapped file; measure at 100k items.
