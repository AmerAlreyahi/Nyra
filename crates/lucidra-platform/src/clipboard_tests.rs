// SPDX-License-Identifier: GPL-3.0-or-later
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
