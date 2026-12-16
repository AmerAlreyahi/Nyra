# PR #55 on the real app (Windows, 2026-12-16)

Before: the installed build of `339c77d9`. After: PR #55's `nyra-windows-x64` artifact (portable
copy, commit `24f4997`, the PR merged with `main`). Both ran on the same demo profile (CC0 photos
and original music, `packaging/store/README.md`), with an empty thumbnail cache.

1. **Search thumbnails.** Start on the Timeline, press Ctrl+K and type `forest`: those photos are
   two screens down, so the Timeline hasn't made their thumbnails. Before: three blank tiles.
   After: the three photos.

   ![Search before and after](search-before-after.png)

2. **Recently played cover.** Music › Covers with one album played. Before: the cover is
   blurry. After: it is as sharp as the Recently added covers.

   ![Recently played before and after](recent-cover-before-after.png)
