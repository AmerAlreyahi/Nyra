# YouTube links

A YouTube link plays in Nyra's own player. Everything it needs comes with Nyra: nothing to install, nothing to
ask. Nyra uses [yt-dlp](https://github.com/yt-dlp/yt-dlp) to find a video's address and
[QuickJS](https://github.com/quickjs-ng/quickjs) where YouTube asks for a script's answer; both run only while a
link is being opened, and end with the answer.

| | |
|---|---|
| AC-YT-1 | A link to a video (watch, youtu.be, shorts, live, embed, music.youtube.com) typed or pasted in the search, in "Open a link", dropped on the window or listed in a playlist file plays in the Player. Its title is the video's. What a link carries about who shared it is not sent. |
| AC-YT-2 | A link's own start time (`t=`) is where it starts. |
| AC-YT-3 | A playlist's link plays the list from the first video, one of a video in a playlist plays that video at once and the list follows it in Up next. At most 200 videos; 50 of a mix, which never ends. |
| AC-YT-4 | The quick way (no script) is tried first and its addresses are checked; refused ones (YouTube gives some that serve only a film's first part) are asked for once more, then with the script. The video after the playing one is made ready, no further. |
| AC-YT-5 | Closing the Player, or opening something else, ends the helper at once, with what it started. |
| AC-YT-6 | A video that is private, removed, for members or for signed-in people says so in words; no connection says that. A page of YouTube that is neither a video nor a playlist says so without going online. |
| AC-YT-7 | When YouTube changed and the helper cannot find a video, Nyra looks for a newer yt-dlp (only while "Check for updates" is on), checks its SHA-256 against the release's list and that list's signature against yt-dlp's own key, keeps it with its own data and tries again. Asked at most once in six hours while Nyra runs. |
| AC-YT-8 | Only addresses of YouTube's own video servers, over https, are opened from the helper's answer. No link, title or list is written to the settings, the library or a log. |
| AC-YT-9 | Every package carries the helpers. Without them (a build of one's own) the card says what is missing. |

The picture: up to 1080p, H.264 where YouTube has it, because every graphics card decodes it.

Not here: signing in, saving a video, subtitles from YouTube, a choice of quality, other sites' pages.
