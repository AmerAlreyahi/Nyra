// SPDX-License-Identifier: GPL-3.0-or-later
//! The OS clipboard for files and pictures (owner 2026-12-12: `arboard`; iced's clipboard is
//! text only). "Copy" on a library tile puts the file there **as a file** where the platform has
//! a file list (Windows `CF_HDROP`, macOS file URLs, Linux `text/uri-list` on X11), else its path
//! as text; the Viewer's "Copy image" puts the picture there.
//!
//! One thread owns the clipboard (`lucidra-clipboard`, made on the first copy, then asleep on its
//! channel: no CPU while idle). It stays: on X11 the copying program serves the data to the
//! others until something else is copied, so the clipboard must outlive the copy. [`copy`]
//! blocks until that thread has answered: call it from a worker, never the UI thread.
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::mpsc;

/// What to copy.
pub enum Content {
    /// Files (a library tile's).
    Files(Vec<PathBuf>),
    /// A picture: `width` × `height` RGBA pixels (8 bits each, not premultiplied). The pixels
    /// are any owner of the bytes (the Viewer's shared texture bytes: no copy on the way).
    Image {
        width: u32,
        height: u32,
        rgba: Box<dyn AsRef<[u8]> + Send>,
    },
}

/// How it went onto the clipboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Copied {
    /// As files (the platform's file list).
    Files,
    /// As text: the paths, one per line (the platform took no file list).
    Paths,
    Image,
}

/// The clipboard could not be reached or took nothing (no display, another program holds it).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Failed;

impl std::fmt::Display for Failed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the clipboard took nothing")
    }
}

impl std::error::Error for Failed {}

/// What the clipboard thread needs of the OS clipboard (the real one: `arboard`; tests: a fake).
pub trait Board {
    fn files(&mut self, paths: &[PathBuf]) -> Result<(), Failed>;
    fn text(&mut self, text: &str) -> Result<(), Failed>;
    fn image(&mut self, width: u32, height: u32, rgba: &[u8]) -> Result<(), Failed>;
}

/// Puts `content` on `board`: files as files, else their paths as text.
pub fn put(board: &mut dyn Board, content: &Content) -> Result<Copied, Failed> {
    match content {
        Content::Files(paths) if paths.is_empty() => Err(Failed),
        Content::Files(paths) => match board.files(paths) {
            Ok(()) => Ok(Copied::Files),
            // ponytail: a platform without a file list (Wayland without XWayland: arboard's X11
            // backend; `wayland-data-control` would add wl-clipboard-rs) gets the paths as text;
            // add that feature if Wayland-only desktops need files.
            Err(Failed) => board.text(&paths_text(paths)).map(|()| Copied::Paths),
        },
        Content::Image {
            width,
            height,
            rgba,
        } => {
            let px: &[u8] = (**rgba).as_ref();
            let want = *width as usize * *height as usize * 4;
            if *width == 0 || *height == 0 || px.len() != want {
                return Err(Failed);
            }
            board.image(*width, *height, px).map(|()| Copied::Image)
        }
    }
}

/// The paths as text: one per line, as the OS writes them (lossy only where not Unicode).
pub fn paths_text(paths: &[PathBuf]) -> String {
    let lines: Vec<String> = (paths.iter())
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    lines.join("\n")
}

/// The OS clipboard through `arboard`.
struct Os(arboard::Clipboard);

impl Board for Os {
    fn files(&mut self, paths: &[PathBuf]) -> Result<(), Failed> {
        self.0.set().file_list(paths).map_err(|_| Failed)
    }

    fn text(&mut self, text: &str) -> Result<(), Failed> {
        self.0.set_text(text).map_err(|_| Failed)
    }

    fn image(&mut self, width: u32, height: u32, rgba: &[u8]) -> Result<(), Failed> {
        let image = arboard::ImageData {
            width: width as usize,
            height: height as usize,
            bytes: std::borrow::Cow::Borrowed(rgba),
        };
        self.0.set_image(image).map_err(|_| Failed)
    }
}

type Job = (Content, mpsc::Sender<Result<Copied, Failed>>);

/// The clipboard thread's inbox (made on the first copy).
static INBOX: Mutex<Option<mpsc::Sender<Job>>> = Mutex::new(None);

/// Puts `content` on the OS clipboard (on the clipboard thread; blocks until it is done).
pub fn copy(content: Content) -> Result<Copied, Failed> {
    let (reply, answer) = mpsc::channel();
    let job = (content, reply);
    let sent = {
        let mut inbox = INBOX.lock().unwrap_or_else(|e| e.into_inner());
        let tx = match inbox.as_ref() {
            Some(tx) => tx.clone(),
            None => {
                let tx = spawn().ok_or(Failed)?;
                *inbox = Some(tx.clone());
                tx
            }
        };
        tx.send(job)
    };
    if let Err(mpsc::SendError(job)) = sent {
        // (the thread is gone: a panic in the OS layer) one new thread, once
        let tx = spawn().ok_or(Failed)?;
        *INBOX.lock().unwrap_or_else(|e| e.into_inner()) = Some(tx.clone());
        tx.send(job).map_err(|_| Failed)?;
    }
    answer.recv().unwrap_or(Err(Failed))
}

/// The clipboard thread: it opens the OS clipboard on its first job (and again after a failed
/// open), then sleeps on its channel between copies.
fn spawn() -> Option<mpsc::Sender<Job>> {
    let (tx, rx) = mpsc::channel::<Job>();
    std::thread::Builder::new()
        .name("lucidra-clipboard".into())
        .spawn(move || {
            let mut board: Option<Os> = None;
            for (content, reply) in rx {
                if board.is_none() {
                    board = arboard::Clipboard::new().ok().map(Os);
                }
                let result = match board.as_mut() {
                    Some(b) => put(b, &content),
                    None => Err(Failed),
                };
                let _ = reply.send(result);
            }
        })
        .ok()?;
    Some(tx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Fake {
        file_lists: bool,
        took: Vec<String>,
    }

    impl Board for Fake {
        fn files(&mut self, paths: &[PathBuf]) -> Result<(), Failed> {
            match self.file_lists {
                true => {
                    self.took.push(format!("files {}", paths.len()));
                    Ok(())
                }
                false => Err(Failed),
            }
        }
        fn text(&mut self, text: &str) -> Result<(), Failed> {
            self.took.push(format!("text {text}"));
            Ok(())
        }
        fn image(&mut self, width: u32, height: u32, rgba: &[u8]) -> Result<(), Failed> {
            self.took
                .push(format!("image {width}x{height} {}", rgba.len()));
            Ok(())
        }
    }

    /// Owner 2026-12-12 (Copy): files go as files where the platform has a file list, else
    /// their paths as text, one per line; nothing to copy is a failure.
    #[test]
    fn owner_2026_12_12_files_go_as_files_else_as_their_paths() {
        let paths = vec![PathBuf::from("/a/b c.jpg"), PathBuf::from("/a/صورة.png")];
        let mut b = Fake {
            file_lists: true,
            ..Fake::default()
        };
        assert_eq!(
            put(&mut b, &Content::Files(paths.clone())),
            Ok(Copied::Files)
        );
        assert_eq!(b.took, ["files 2"]);
        let mut b = Fake::default();
        assert_eq!(
            put(&mut b, &Content::Files(paths.clone())),
            Ok(Copied::Paths)
        );
        assert_eq!(b.took, ["text /a/b c.jpg\n/a/صورة.png"]);
        assert_eq!(put(&mut b, &Content::Files(Vec::new())), Err(Failed));
    }

    /// Owner 2026-12-12 (Copy image): the picture goes as RGBA; a size that does not match its
    /// bytes is refused (never read past them).
    #[test]
    fn owner_2026_12_12_a_picture_goes_whole_and_a_bad_one_is_refused() {
        let mut b = Fake::default();
        let image = |w: u32, h: u32, n: usize| Content::Image {
            width: w,
            height: h,
            rgba: Box::new(vec![7u8; n]),
        };
        assert_eq!(put(&mut b, &image(3, 2, 24)), Ok(Copied::Image));
        assert_eq!(b.took, ["image 3x2 24"]);
        assert_eq!(put(&mut b, &image(3, 2, 23)), Err(Failed));
        assert_eq!(put(&mut b, &image(0, 2, 0)), Err(Failed));
    }
}
