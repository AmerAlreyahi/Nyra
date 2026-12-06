# 2026-12-06 — image viewer (builder)

Branch `claude/image-viewer` (worktree), based on `claude/sleepy-cannon-e4uhiu` while the audio
builder finished on the main checkout. Phase 1 → v0.1.

## Done
- Spec `docs/specs/image-viewer.md`: AC-VIEW-1…12, out of scope (HEIC/AVIF bundling, RAW, ICC,
  animation, tiles, compare / slideshow / trash / rename / wallpaper, single instance, smooth zoom,
  Settings › Viewer, glass), differences from the designs, test map.
- ADR 0011: own priority pool (not rayon) with cancel tickets and caught panics; generations per
  image; preview → screen (DCT-scaled) → full on zoom; levels swapped in after
  `iced_runtime::image::allocate`; 256 MB pixel LRU; full level capped at 8192 px (no tiles yet);
  sRGB assumed.
- `lucidra-media::image` (formats, natural sort, folder, decoders, orientation, EXIF facts, pool,
  ByteLru, test fixtures incl. an EXIF writer); app `viewer.rs`, `viewer/zoom.rs`,
  `view/viewer.rs`, `view/photo.rs`; Ctrl+O now opens images and music; drops route by type;
  `lucidra <path>`; `--self-test-image`; `[viewer]` settings; `lucidra-platform::reveal`.
- Goldens `viewer-*` (10 states) compared with `design/screens/viewer-*` side by side; fixed: no
  scrims over transparent images, the error card without details, `2` = 200 %.
- Installers: Open with (Inno HKCU OpenWithProgids, MSIX file type association, desktop MimeType);
  CI: nasm everywhere, AVIF lint + test on Linux, image smokes on every shipped copy.

## Found
- The disk was full at the start (0 MB free): removed idle, regenerable build caches
  (`target/spikes-bc` 6.5 GB, two scratch targets ~1.5 GB). Nothing else touched.
- Measuring RSS caught a real bug: the 160 px EXIF preview made the zoom look short of pixels, so
  every open also decoded the full 24 MP level (~+290 MB on lavapipe). Fixed with a test.
- iced re-exports `image::allocate` only with its `image` feature (which builds every `image`
  codec); `iced_runtime` (already in the tree) gives it directly.
- Ubuntu ships libdav1d only as a shared library: linking it would tie the binary to one distro's
  soname, so AVIF stays out of the shipped builds until dav1d is bundled.
- iced's `every_string_is_used` test greps `s.<key>`: rustfmt splitting `s\n.v_months` hid a use.

## Open
- CI on all OS (first run of the Windows nasm step and the Inno registry smoke).
- Owner: ADR 0011 §6–7, dimmed vs hidden toolbar actions, the manual test on real GPUs.
