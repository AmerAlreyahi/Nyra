// SPDX-License-Identifier: GPL-3.0-or-later
//! The event thread: file loading, tracks, mpv events.

use super::*;
use crate::disc;
use crate::video::{Page, Source};
use lucidra_core::{remote, tube};

/// How mpv may open what it is about to.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Way {
    Link,
    /// A server's film: the app reads it.
    Server,
    /// A page's film: its addresses were found.
    Page,
    /// A file, once it was looked at ([`refuse`]).
    File,
    Refused(&'static str),
}

/// Only what the app asked for (its path, and as mpv was given it) is opened, whatever a file or a list on
/// the net leads mpv to next. Decided by the names alone: looking at a path on another computer signs in to
/// it, on Windows, so nothing refused here may be looked at.
pub(super) fn way(asked: Option<(&Path, &CStr)>, next: &CStr) -> Way {
    match asked {
        Some((file, given)) if tube::of(file).is_some() => match given == next {
            true => Way::Page,
            false => Way::Refused("a page that leads elsewhere"),
        },
        Some((file, _)) if film::is_link(file) => match film::is_link(&c_path(next)) {
            true => Way::Link,
            false => Way::Refused("a link that leads to a file"),
        },
        Some((file, given)) if given == next => match remote::is_remote(file) {
            true => Way::Server,
            false => Way::File,
        },
        _ => Way::Refused("not what was asked for"),
    }
}

/// mpv's `on_load` hook (event thread, mpv waits): a file that must not be opened is pointed at
/// nothing and reported failed at once; else the subtitles named like it are set as its
/// `sub-files` (instead of mpv's `sub-auto`, which loads every match, however many or large).
pub(super) fn on_load(core: &Core, api: &ffi::VideoApi, on_event: &dyn Fn(VideoEvent)) {
    let Some(name) = core.get_string(c"stream-open-filename") else {
        return;
    };
    let path = c_path(&name);
    let asked = core.shared().load.clone();
    let why = match way(asked.as_ref().map(|l| (l.file.as_path(), &*l.path)), &name) {
        Way::Link => return link(core, api, &path),
        // (by the path the app gave: mpv's own copy of it may be spelled otherwise)
        Way::Server => match (core.server.zip(asked.as_ref())).map(|(find, l)| find(&l.file)) {
            Some(Ok(file)) => match core.feeds.offer(&file, true) {
                Some(film) => return server(core, api, &film),
                None => Some(super::super::TOO_OLD.into()),
            },
            Some(Err(why)) => Some(why),
            None => Some("no server".into()),
        },
        Way::Page => match (core.page.zip(asked.as_ref())).and_then(|(find, l)| find(&l.file)) {
            Some(p) => return page(core, api, &p),
            None => Some("youtube: not found yet".into()),
        },
        Way::File => match disc::look_if_one(&path) {
            Some(disc) => {
                let pick = asked.map(|l| l.pick).unwrap_or_default();
                match discs::on_load(core, api, disc, pick, on_event) {
                    Ok(()) => return,
                    Err(why) => Some(why.into()),
                }
            }
            None => refuse(&path).map(String::from),
        },
        Way::Refused(why) => Some(why.into()),
    };
    if let Some(why) = why {
        // (an unknown protocol fails at once, without touching the disk or the network)
        let nothing = c"lucidra-refused://";
        let mut p = nothing.as_ptr();
        // SAFETY: STRING data is a pointer to a `char *`; writable during on_load.
        unsafe {
            (api.set_property)(
                core.handle,
                c"stream-open-filename".as_ptr(),
                ffi::FORMAT_STRING,
                (&raw mut p).cast::<c_void>(),
            )
        };
        let mut s = core.shared();
        let id = s.starting;
        if let Some(l) = s.load.clone().filter(|l| l.is(id) || l.path == name) {
            s.load = None;
            drop(s);
            on_event(VideoEvent::Failed {
                path: l.file.clone(),
                message: why,
            });
        }
        return;
    }
    quick::on_load(core, api, &path);
    let subs = subtitles_for(&path);
    if subs.is_empty() {
        return;
    }
    let names: Vec<CString> = subs.iter().map(|p| path_c(p)).collect();
    set_list(core, api, c"file-local-options/sub-files", &names);
}

/// Sets a per-file option that is a list of names (during `on_load`).
fn set_list(core: &Core, api: &ffi::VideoApi, option: &CStr, names: &[CString]) {
    let mut values: Vec<ffi::mpv_node> = names
        .iter()
        .map(|n| ffi::mpv_node {
            u: ffi::mpv_node_value {
                string: n.as_ptr() as *mut c_char,
            },
            format: ffi::FORMAT_STRING,
        })
        .collect();
    let mut list = ffi::mpv_node_list {
        num: values.len() as c_int,
        values: values.as_mut_ptr(),
        keys: std::ptr::null_mut(),
    };
    let mut node = ffi::mpv_node {
        u: ffi::mpv_node_value {
            list: &raw mut list,
        },
        format: ffi::FORMAT_NODE_ARRAY,
    };
    // SAFETY: a NODE_ARRAY of strings that outlive the call (mpv copies them); per-file options
    // may be set during on_load.
    unsafe {
        (api.set_property)(
            core.handle,
            option.as_ptr(),
            ffi::FORMAT_NODE,
            (&raw mut node).cast::<c_void>(),
        )
    };
}

/// What a link needs and a file must not have.
fn link(core: &Core, api: &ffi::VideoApi, path: &Path) {
    for (name, value) in [
        (c"file-local-options/network-timeout", c"20"),
        // (mpv keeps 150 MB ahead and 50 behind of a link: a minute or so of 4K is plenty)
        (c"file-local-options/demuxer-max-bytes", c"48MiB"),
        (c"file-local-options/demuxer-max-back-bytes", c"16MiB"),
        // (what a list names; which of it is opened is `on_load`'s to say)
        (c"file-local-options/access-references", c"yes"),
    ] {
        quick::set(core, api, name, value);
    }
    // A radio's small list: read as that and nothing else; its first entry comes back through `on_load`.
    // ponytail: known by its name; a list under another name does not play. Look at its type if asked for.
    let list = path.to_string_lossy();
    let list = list.split(['?', '#']).next().unwrap_or_default();
    if [".m3u", ".pls"]
        .iter()
        .any(|e| list.to_lowercase().ends_with(e))
    {
        quick::set(core, api, c"file-local-options/demuxer", c"playlist");
        return;
    }
    net_alone(core, api);
}

/// A server's film: read by the app, which alone knows its address and its key.
fn server(core: &Core, api: &ffi::VideoApi, film: &std::ffi::CStr) {
    for (name, value) in [
        (c"file-local-options/demuxer-max-bytes", c"48MiB"),
        (c"file-local-options/demuxer-max-back-bytes", c"16MiB"),
    ] {
        quick::set(core, api, name, value);
    }
    // A film in one file and nothing else: a list of pieces (HLS, DASH, concat) may name another computer or a
    // file here, and what is on a server need not be its owner's own. (FFmpeg itself opens nothing.)
    const KINDS: &str =
        "mov,mp4,m4a,3gp,3g2,mj2,matroska,webm,avi,mpegts,mpeg,flv,asf,ogg,yuv4mpegpipe";
    let only = cstring(&format!(
        "format_whitelist=%{}%{KINDS},protocol_whitelist=data",
        KINDS.len()
    ));
    quick::set(core, api, c"file-local-options/demuxer", c"lavf");
    quick::set(core, api, c"file-local-options/demuxer-lavf-o", &only);
    quick::set(core, api, c"stream-open-filename", film);
}

/// A page's film: its picture, and its sound beside it, each read by itself.
fn page(core: &Core, api: &ffi::VideoApi, at: &Page) {
    for (name, value) in [
        (c"file-local-options/network-timeout", c"20"),
        (c"file-local-options/demuxer-max-bytes", c"48MiB"),
        (c"file-local-options/demuxer-max-back-bytes", c"16MiB"),
        // (a live stream is a list of its pieces: `net_alone` keeps them on the net)
        (c"file-local-options/access-references", c"yes"),
    ] {
        quick::set(core, api, name, value);
    }
    let agent = cstring(&at.agent);
    quick::set(core, api, c"file-local-options/user-agent", &agent);
    let open = |from: &Source, first: bool| match from {
        Source::Address(url) => cstring(url),
        Source::Pieces(file, url) => core
            .feeds
            .offer(file, first)
            .unwrap_or_else(|| cstring(url)),
    };
    let picture = open(&at.picture, true);
    if let Some(sound) = &at.sound {
        let sound = open(sound, false);
        set_list(core, api, c"file-local-options/audio-files", &[sound]);
    }
    net_alone(core, api);
    quick::set(core, api, c"stream-open-filename", &picture);
}

/// What is read from the net leads to nothing but the net.
fn net_alone(core: &Core, api: &ffi::VideoApi) {
    // It is FFmpeg's to read, not mpv's own formats that name files (EDL, cue): a live stream is a
    // list of pieces, and FFmpeg keeps to these kinds of address for them, never a file. (`%n%`: mpv's
    // quoting of a value with commas in it.)
    const NET: &str = "http,https,tls,tcp,udp,rtp,rtsp,rtmp,rtmps,mmsh,mmst,httpproxy,crypto,data";
    let only = cstring(&format!("protocol_whitelist=%{}%{NET}", NET.len()));
    quick::set(core, api, c"file-local-options/demuxer", c"lavf");
    quick::set(core, api, c"file-local-options/demuxer-lavf-o", &only);
}

/// mpv's `on_preloaded` hook: the film's tracks are known, its decoders not made yet.
fn on_preloaded(core: &Core, api: &ffi::VideoApi) {
    let of = |i: i64, what: &str| cstring(&format!("track-list/{i}/{what}"));
    let tracks = (core.get_i64(c"track-list/count").unwrap_or(0)).clamp(0, 64);
    let largest = (0..tracks)
        .filter_map(|i| {
            Some((
                core.get_i64(&of(i, "demux-w"))?,
                core.get_i64(&of(i, "demux-h"))?,
            ))
        })
        .max_by_key(|(w, h)| w * h);
    if let Some(n) = largest.and_then(|(w, h)| decoder_threads(w, h)) {
        let n = cstring(&n.to_string());
        quick::set(core, api, c"file-local-options/vd-lavc-threads", &n);
    }
}

/// How many threads decode a film of this size; `None`: mpv's own choice, one per core. Each holds
/// pictures of its own: a Full HD film the graphics card does not decode kept 72 MB on a 20-core PC for
/// threads it has no work for (2026-12-24). A larger film needs them.
pub(super) fn decoder_threads(w: i64, h: i64) -> Option<u32> {
    (w > 0 && h > 0 && w * h <= 1920 * 1088).then_some(4)
}

/// mpv's `track-list` node as [`Track`]s (video tracks included; the app shows audio and subs).
///
/// # Safety
/// `node` must be a node mpv handed over (valid during this call).
pub(super) unsafe fn tracks(node: &ffi::mpv_node) -> Vec<Track> {
    let mut out = Vec::new();
    // SAFETY: forwarded: every node read here is part of `node`.
    unsafe {
        for t in ffi::node_items(node) {
            let get = |k: &CStr| ffi::node_get(t, k);
            let kind = match get(c"type").and_then(|n| ffi::node_str(n)).as_deref() {
                Some("video") => TrackKind::Video,
                Some("audio") => TrackKind::Audio,
                Some("sub") => TrackKind::Subtitle,
                _ => continue,
            };
            let Some(id) = get(c"id").and_then(|n| ffi::node_i64(n)) else {
                continue;
            };
            let channels = get(c"demux-channel-count")
                .and_then(|n| ffi::node_i64(n))
                .or_else(|| get(c"audio-channels").and_then(|n| ffi::node_i64(n)));
            out.push(Track {
                kind,
                id,
                title: get(c"title").and_then(|n| ffi::node_str(n)),
                lang: get(c"lang").and_then(|n| ffi::node_str(n)),
                codec: get(c"codec").and_then(|n| ffi::node_str(n)),
                channels,
                external: get(c"external")
                    .and_then(|n| ffi::node_flag(n))
                    .unwrap_or(false),
                file: get(c"external-filename")
                    .and_then(|n| ffi::node_str(n))
                    .map(PathBuf::from),
                // (the second subtitle is selected too; the app keeps that one itself)
                selected: get(c"selected")
                    .and_then(|n| ffi::node_flag(n))
                    .unwrap_or(false)
                    && get(c"main-selection").and_then(|n| ffi::node_i64(n)) != Some(1),
            });
        }
    }
    out
}

/// mpv's `chapter-list` node: where each chapter starts and its title.
///
/// # Safety
/// `node` must be a node mpv handed over (valid during this call).
unsafe fn chapters(node: &ffi::mpv_node) -> Vec<(f64, Option<String>)> {
    // SAFETY: forwarded: every node read here is part of `node`.
    unsafe {
        ffi::node_items(node)
            .iter()
            .filter_map(|c| {
                let at = ffi::node_get(c, c"time").and_then(|n| ffi::node_f64(n))?;
                let title = ffi::node_get(c, c"title")
                    .and_then(|n| ffi::node_str(n))
                    .filter(|t| !t.trim().is_empty());
                Some((at.max(0.0), title))
            })
            .collect()
    }
}

/// The event thread: mpv's events as [`VideoEvent`]s; while playing and wanted, the position
/// when its whole second changes. Blocks while paused or idle (no timer).
pub(super) fn events(core: &Core, api: &ffi::VideoApi, on_event: &dyn Fn(VideoEvent)) {
    let mut next_position: Option<Instant> = None;
    let (mut dw, mut dh) = (0u32, 0u32);
    // (a seek under way, a slow source: either is a wait; told only when the answer changes)
    let (mut seeking, mut starved) = (false, false);
    // (a live link gets longer with every piece that comes: told once a second)
    let (mut live, mut told) = (false, 0.0f64);
    loop {
        let (playing, wanted) = {
            let s = core.shared();
            (s.loaded && !s.paused, s.want_position)
        };
        if !(playing && wanted) {
            next_position = None;
        }
        let timeout = match (playing && wanted, next_position) {
            (true, Some(t)) => t.saturating_duration_since(Instant::now()).as_secs_f64(),
            (true, None) => 0.0,
            _ => -1.0,
        };
        // SAFETY: the handle lives until this thread has ended (see `VideoMpv`).
        let ev = unsafe { &*(core.lib.wait_event)(core.handle, timeout) };
        match ev.event_id {
            ffi::EVENT_SHUTDOWN => return,
            ffi::EVENT_HOOK if !ev.data.is_null() => {
                // SAFETY: HOOK carries an mpv_event_hook; mpv waits until it is continued.
                let id = unsafe { (*(ev.data as *const ffi::mpv_event_hook)).id };
                // (continued by the guard's drop, also if `on_load` panics: mpv never hangs)
                let _go_on = Continue { core, api, id };
                match ev.reply_userdata {
                    PRELOADED => on_preloaded(core, api),
                    _ => on_load(core, api, on_event),
                }
            }
            ffi::EVENT_SET_PROPERTY_REPLY if ev.reply_userdata == PRESET => {
                core.frames.quiet(SETTLES);
            }
            // (a playing film is drawn by mpv with its next frame only: a glide would step at the
            // film's own 24 a second)
            ffi::EVENT_SET_PROPERTY_REPLY if ev.reply_userdata == STEP => core.frames.again(),
            ffi::EVENT_COMMAND_REPLY if ev.reply_userdata == tune::SAVED => {
                core.picture_saved(ev.error, on_event);
            }
            ffi::EVENT_COMMAND_REPLY if ev.reply_userdata == record::RECORDED => {
                core.recorded(ev.error, on_event);
            }
            ffi::EVENT_COMMAND_REPLY if ev.reply_userdata != 0 => {
                // SAFETY: COMMAND_REPLY carries an mpv_event_command (or NULL on old mpv).
                let id = (!ev.data.is_null())
                    .then(|| unsafe {
                        ffi::node_map_i64(
                            &(*(ev.data as *const ffi::mpv_event_command)).result,
                            c"playlist_entry_id",
                        )
                    })
                    .flatten();
                let mut s = core.shared();
                if let Some(l) = s.load.as_mut().filter(|l| l.reply == ev.reply_userdata) {
                    l.replied = true;
                    l.id = id;
                    if ev.error < 0 {
                        let path = l.file.clone();
                        s.load = None;
                        drop(s);
                        on_event(VideoEvent::Failed {
                            path,
                            message: core.error_text(ev.error),
                        });
                    }
                }
            }
            ffi::EVENT_START_FILE if !ev.data.is_null() => {
                // SAFETY: START_FILE carries an mpv_event_start_file.
                let id =
                    unsafe { (*(ev.data as *const ffi::mpv_event_start_file)).playlist_entry_id };
                let mut s = core.shared();
                s.starting = Some(id);
                if let Some(l) = s.load.as_mut().filter(|l| l.replied && l.id.is_none()) {
                    l.id = Some(id);
                }
            }
            ffi::EVENT_FILE_LOADED => {
                let mut s = core.shared();
                let id = s.starting;
                let Some(l) = s.load.clone().filter(|l| l.is(id)) else {
                    continue; // replaced before it loaded
                };
                s.load = None;
                s.loaded = true;
                s.current = id.map(|i| (i, l.file.clone()));
                let length = s.quick.as_ref().map(|q| q.length);
                let before = match l.again {
                    true => s.quick.take(),
                    false => None,
                };
                drop(s);
                // the new file's frames from here on (its size comes with VIDEO_RECONFIG)
                (dw, dh) = (0, 0);
                (live, told) = (false, 0.0);
                core.frames.loaded();
                if l.start > 0.0 {
                    let to = cstring(&format!("{:.3}", l.start));
                    core.command(&[c"seek", &to, c"absolute+exact"]);
                }
                next_position = None;
                if l.again {
                    if let Some(q) = before {
                        q.restore(core);
                    }
                    continue;
                }
                on_event(VideoEvent::Loaded {
                    path: l.file.clone(),
                    duration: length.or_else(|| core.get_double(c"duration")),
                });
            }
            ffi::EVENT_END_FILE if !ev.data.is_null() => {
                // SAFETY: END_FILE carries an mpv_event_end_file.
                let end = unsafe { &*(ev.data as *const ffi::mpv_event_end_file) };
                let id = Some(end.playlist_entry_id);
                let mut s = core.shared();
                let error = end.reason == ffi::END_ERROR;
                let turned = end.reason == ffi::END_REDIRECT && end.playlist_insert_id > 0;
                let failed = if let (true, Some(l)) = (turned, s.load.as_mut().filter(|l| l.is(id)))
                {
                    // (a radio's link is often a small list of streams: the load goes on with it)
                    l.id = Some(end.playlist_insert_id);
                    None
                } else if let Some(l) = s.load.clone().filter(|l| l.is(id)) {
                    // the load ended before it loaded: it could not be opened
                    s.load = None;
                    s.loaded = false;
                    (error || end.reason == ffi::END_EOF).then(|| l.file.clone())
                } else if let Some((_, file)) = s.current.clone().filter(|(c, _)| Some(*c) == id) {
                    s.loaded = false;
                    error.then_some(file)
                } else {
                    None
                };
                drop(s);
                if let Some(path) = failed {
                    on_event(VideoEvent::Failed {
                        path,
                        message: core.error_text(end.error),
                    });
                }
            }
            ffi::EVENT_VIDEO_RECONFIG => {
                // the size now, not at the next property batch (the render thread fits to it)
                if let (Some(w), Some(h)) = (core.get_i64(c"dwidth"), core.get_i64(c"dheight")) {
                    dw = u32::try_from(w).unwrap_or(0);
                    dh = u32::try_from(h).unwrap_or(0);
                    core.frames.set_video(dw, dh);
                }
                let gamma = core.get_string(c"video-params/gamma").unwrap_or_default();
                core.frames.set_range(&gamma.to_string_lossy());
                sync_rotate(core);
            }
            ffi::EVENT_PLAYBACK_RESTART => {
                sync_rotate(core);
                if let Some(t) = core.get_double(c"time-pos") {
                    next_position = Some(Instant::now() + to_next_second(t));
                    on_event(VideoEvent::Position(t.max(0.0)));
                }
            }
            ffi::EVENT_PROPERTY_CHANGE if !ev.data.is_null() => {
                // SAFETY: PROPERTY_CHANGE carries an mpv_event_property; `data` is NULL when the
                // property is unavailable (format NONE).
                let p = unsafe { &*(ev.data as *const ffi::mpv_event_property) };
                if p.data.is_null() {
                    continue;
                }
                match (ev.reply_userdata, p.format) {
                    (1, ffi::FORMAT_FLAG) => {
                        // SAFETY: FLAG data points at an int.
                        let paused = unsafe { *(p.data as *const c_int) } != 0;
                        core.shared().paused = paused;
                        on_event(VideoEvent::Paused(paused));
                        // while paused the position changes only by a seek or a frame step:
                        // watch it then (a few events), never while playing (one per frame)
                        // SAFETY: a live handle; observation id 8.
                        unsafe {
                            match paused {
                                true => (core.lib.observe_property)(
                                    core.handle,
                                    8,
                                    c"time-pos".as_ptr(),
                                    ffi::FORMAT_DOUBLE,
                                ),
                                false => (core.lib.unobserve_property)(core.handle, 8),
                            }
                        };
                    }
                    (2, ffi::FORMAT_DOUBLE) => {
                        // SAFETY: DOUBLE data points at a double.
                        let d = unsafe { *(p.data as *const f64) };
                        // (a film opened without its table: mpv knows only the pieces read so far)
                        if !d.is_finite() || d <= 0.0 || core.shared().quick.is_some() {
                            continue;
                        }
                        if !live && online(core) && core.is_live() {
                            live = true;
                            on_event(VideoEvent::Live);
                        }
                        if !live || (d - told).abs() >= 1.0 {
                            told = d;
                            on_event(VideoEvent::Duration(d));
                        }
                    }
                    (3, ffi::FORMAT_FLAG) => {
                        // SAFETY: FLAG data points at an int.
                        let eof = unsafe { *(p.data as *const c_int) } != 0;
                        if eof && core.shared().loaded {
                            on_event(VideoEvent::Ended);
                        }
                    }
                    (4, ffi::FORMAT_DOUBLE) => {
                        // SAFETY: DOUBLE data points at a double.
                        let v = unsafe { *(p.data as *const f64) };
                        if v.is_finite() {
                            on_event(VideoEvent::Speed(v));
                        }
                    }
                    (5, ffi::FORMAT_NODE) => {
                        // SAFETY: NODE data points at an mpv_node valid during this event.
                        let list = unsafe { tracks(&*(p.data as *const ffi::mpv_node)) };
                        on_event(VideoEvent::Tracks(list));
                    }
                    (9, ffi::FORMAT_NODE) => {
                        // SAFETY: NODE data points at an mpv_node valid during this event.
                        let list = unsafe { chapters(&*(p.data as *const ffi::mpv_node)) };
                        on_event(VideoEvent::Chapters(list));
                    }
                    (tune::DEVICES, ffi::FORMAT_NODE) => {
                        // SAFETY: NODE data points at an mpv_node valid during this event.
                        let list = unsafe { tune::devices(&*(p.data as *const ffi::mpv_node)) };
                        on_event(VideoEvent::Devices(list));
                    }
                    (10 | 11, ffi::FORMAT_FLAG) => {
                        // SAFETY: FLAG data points at an int.
                        let on = unsafe { *(p.data as *const c_int) } != 0;
                        let before = seeking || starved;
                        match ev.reply_userdata {
                            10 => seeking = on,
                            _ => starved = on,
                        }
                        if (seeking || starved) != before {
                            on_event(VideoEvent::Waiting(seeking || starved));
                        }
                    }
                    (discs::MENU, ffi::FORMAT_FLAG) => {
                        // SAFETY: FLAG data points at an int.
                        let on = unsafe { *(p.data as *const c_int) } != 0;
                        on_event(VideoEvent::DiscMenu(on));
                    }
                    (discs::EDITION, ffi::FORMAT_INT64) => {
                        // SAFETY: INT64 data points at an int64.
                        let n = unsafe { *(p.data as *const i64) };
                        on_event(VideoEvent::DiscTitle(n));
                    }
                    (8, ffi::FORMAT_DOUBLE) => {
                        // SAFETY: DOUBLE data points at a double.
                        let t = unsafe { *(p.data as *const f64) };
                        if t.is_finite() && core.shared().want_position {
                            on_event(VideoEvent::Position(t.max(0.0)));
                        }
                    }
                    (6 | 7, ffi::FORMAT_INT64) => {
                        // SAFETY: INT64 data points at an int64.
                        let v = unsafe { *(p.data as *const i64) };
                        let v = u32::try_from(v).unwrap_or(0);
                        match ev.reply_userdata {
                            6 => dw = v,
                            _ => dh = v,
                        }
                        core.frames.set_video(dw, dh);
                        sync_rotate(core);
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        let (playing, wanted) = {
            let s = core.shared();
            (s.loaded && !s.paused, s.want_position)
        };
        if playing && wanted {
            let now = Instant::now();
            if next_position.is_none_or(|t| now >= t) {
                // (a failed read waits a second too: never a zero-timeout loop)
                next_position = Some(
                    now + match core.get_double(c"time-pos") {
                        Some(t) => {
                            on_event(VideoEvent::Position(t.max(0.0)));
                            to_next_second(t)
                        }
                        None => Duration::from_secs(1),
                    },
                );
            }
        }
    }
}

/// Whether what plays came from a link.
fn online(core: &Core) -> bool {
    (core.shared().current.as_ref()).is_some_and(|(_, file)| film::is_link(file))
}

/// The film's own rotation flag (an iPhone's portrait film), read again wherever the picture's
/// shape is: the decoder's params (`video-rotate=no` keeps mpv from applying it to the frame,
/// see `VideoMpv::new`), else the player's, else the container's own note on its video track
/// (older mpv has no params of the kind, or has them late).
fn sync_rotate(core: &Core) {
    let params = [c"video-dec-params/rotate", c"video-params/rotate"]
        .into_iter()
        .find_map(|name| core.get_i64(name).filter(|d| *d != 0));
    let flag = params.or_else(|| {
        let tracks = core.get_i64(c"track-list/count")?.clamp(0, 64);
        (0..tracks).find_map(|i| {
            let of = |what: &str| cstring(&format!("track-list/{i}/{what}"));
            let kind = core.get_string(&of("type"))?;
            if kind.to_bytes() != b"video" {
                return None;
            }
            core.get_i64(&of("demux-rotation"))
        })
    });
    if let Some(degrees) = flag {
        core.frames.set_rotate(degrees);
    }
}
