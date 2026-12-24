// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

/// AC-PF-12: a dragged address is a link; other text is not, nor an address that is not for playing.
#[test]
fn ac_pf_12_only_a_whole_address_is_a_link() {
    let link = "https://a.org/live.m3u8";
    for text in [
        link,
        "https://a.org/live.m3u8\r\nThe page's title",
        " https://a.org/live.m3u8 ",
    ] {
        assert_eq!(link_of(text).as_deref(), Some(link), "{text:?}");
    }
    for text in [
        "",
        "a.org/live",
        "hello there",
        "file:///C:/a.mkv",
        "javascript:x",
        "see https://a.org",
    ] {
        assert_eq!(link_of(text), None, "{text:?}");
    }
}

#[cfg(windows)]
mod drops {
    use std::cell::RefCell;

    use windows::Win32::Foundation::{DV_E_FORMATETC, E_NOTIMPL, GlobalFree, HGLOBAL, POINTL};
    use windows::Win32::System::Com::{
        FORMATETC, IAdviseSink, IDataObject, IDataObject_Impl, IEnumFORMATETC, IEnumSTATDATA,
        STGMEDIUM, STGMEDIUM_0, TYMED_HGLOBAL,
    };
    use windows::Win32::System::DataExchange::RegisterClipboardFormatW;
    use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
    use windows::Win32::System::Ole::{DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK};
    use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
    use windows::core::{BOOL, HRESULT, Ref, Result, implement, w};

    use super::super::windows_impl::target;
    use super::*;

    /// What a browser or Explorer drags: one format and its bytes.
    #[implement(IDataObject)]
    struct Dragged(u16, Vec<u8>);

    impl IDataObject_Impl for Dragged_Impl {
        fn GetData(&self, ask: *const FORMATETC) -> Result<STGMEDIUM> {
            // SAFETY: the caller's filled FORMATETC; fresh memory of the bytes' size, the caller frees it.
            unsafe {
                if (*ask).cfFormat != self.0 {
                    return Err(DV_E_FORMATETC.into());
                }
                let memory: HGLOBAL = GlobalAlloc(GMEM_MOVEABLE, self.1.len())?;
                let to = GlobalLock(memory).cast::<u8>();
                if to.is_null() {
                    let _ = GlobalFree(Some(memory));
                    return Err(E_NOTIMPL.into());
                }
                to.copy_from_nonoverlapping(self.1.as_ptr(), self.1.len());
                let _ = GlobalUnlock(memory);
                Ok(STGMEDIUM {
                    tymed: TYMED_HGLOBAL.0 as u32,
                    u: STGMEDIUM_0 { hGlobal: memory },
                    pUnkForRelease: std::mem::ManuallyDrop::new(None),
                })
            }
        }
        fn GetDataHere(&self, _: *const FORMATETC, _: *mut STGMEDIUM) -> Result<()> {
            Err(E_NOTIMPL.into())
        }
        fn QueryGetData(&self, _: *const FORMATETC) -> HRESULT {
            E_NOTIMPL
        }
        fn GetCanonicalFormatEtc(&self, _: *const FORMATETC, _: *mut FORMATETC) -> HRESULT {
            E_NOTIMPL
        }
        fn SetData(&self, _: *const FORMATETC, _: *const STGMEDIUM, _: BOOL) -> Result<()> {
            Err(E_NOTIMPL.into())
        }
        fn EnumFormatEtc(&self, _: u32) -> Result<IEnumFORMATETC> {
            Err(E_NOTIMPL.into())
        }
        fn DAdvise(&self, _: *const FORMATETC, _: u32, _: Ref<'_, IAdviseSink>) -> Result<u32> {
            Err(E_NOTIMPL.into())
        }
        fn DUnadvise(&self, _: u32) -> Result<()> {
            Err(E_NOTIMPL.into())
        }
        fn EnumDAdvise(&self) -> Result<IEnumSTATDATA> {
            Err(E_NOTIMPL.into())
        }
    }

    thread_local!(static TOLD: RefCell<Vec<Dropped>> = const { RefCell::new(Vec::new()) });

    fn wide(s: &str) -> Vec<u8> {
        s.encode_utf16()
            .chain([0])
            .flat_map(u16::to_ne_bytes)
            .collect()
    }

    /// Drags it over the window and drops it: what the source is told, and what Nyra is.
    fn drop_it(cf: u16, bytes: Vec<u8>, allowed: DROPEFFECT) -> (DROPEFFECT, Vec<Dropped>) {
        let from: IDataObject = Dragged(cf, bytes).into();
        let to = target(|d| TOLD.with_borrow_mut(|t| t.push(d)));
        let (keys, at) = (MODIFIERKEYS_FLAGS(0), POINTL::default());
        let mut effect = allowed;
        // SAFETY: live objects of this thread; the effect outlives each call.
        unsafe {
            to.DragEnter(&from, keys, at, &mut effect).unwrap();
            let said = effect;
            to.DragOver(keys, at, &mut effect).unwrap();
            assert_eq!(effect, said);
            match said.0 {
                0 => to.DragLeave().unwrap(),
                _ => to.Drop(&from, keys, at, &mut effect).unwrap(),
            }
            (said, TOLD.take())
        }
    }

    #[test]
    fn ac_pf_12_a_browsers_link_and_explorers_files_are_taken() {
        // SAFETY: a NUL-ended name.
        let url = unsafe { RegisterClipboardFormatW(w!("UniformResourceLocatorW")) } as u16;
        let link = || Dropped::Link("https://a.org/live.m3u8".into());
        for (cf, allowed) in [
            (url, DROPEFFECT_LINK),
            (13, DROPEFFECT_COPY),
            (url, DROPEFFECT(7)),
        ] {
            let (said, told) = drop_it(cf, wide("https://a.org/live.m3u8"), allowed);
            assert_eq!(said.0 & allowed.0, said.0, "only what the source allows");
            let held = Held::Link("https://a.org/live.m3u8".into());
            assert_eq!(
                told,
                [Dropped::Over(Some(held)), Dropped::Over(None), link()]
            );
        }
        // DROPFILES: where the names start, a point, whether they are wide; then the names
        let mut files: Vec<u8> = [20u32, 0, 0, 0, 1]
            .into_iter()
            .flat_map(u32::to_ne_bytes)
            .collect();
        files.extend(wide("C:\\f\\فيلم.mkv"));
        files.extend(wide("C:\\f\\b.m3u8"));
        files.extend([0, 0]);
        let (_, told) = drop_it(15, files, DROPEFFECT(7));
        let file = |p: &str| Dropped::File(p.into());
        assert_eq!(
            told,
            [
                Dropped::Over(Some(Held::Files("C:\\f\\فيلم.mkv".into(), 2))),
                Dropped::Over(None),
                file("C:\\f\\فيلم.mkv"),
                file("C:\\f\\b.m3u8")
            ]
        );
    }

    #[test]
    fn ac_pf_12_anything_else_is_refused_in_the_air() {
        for (cf, bytes) in [
            (13, wide("just some words")),
            (13, vec![]),
            (13, vec![0x41]),
            (1, wide("https://a.org/x")),
        ] {
            let (said, told) = drop_it(cf, bytes, DROPEFFECT(7));
            assert!(said.0 == 0 && told.is_empty(), "{told:?}");
        }
    }

    /// Ours takes the place of the target the window has (winit's) and is the one a drag finds.
    #[test]
    fn ac_pf_12_it_takes_winits_place_on_a_real_window() {
        use windows::Win32::System::Ole::{
            OleInitialize, OleUninitialize, RegisterDragDrop, RevokeDragDrop,
        };
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WINDOW_STYLE,
        };
        // SAFETY: a hidden window of this thread, with OLE set up on it as winit does; all undone below.
        unsafe {
            OleInitialize(None).unwrap();
            let window = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                None,
                WINDOW_STYLE(0),
                0,
                0,
                10,
                10,
                None,
                None,
                None,
                None,
            )
            .unwrap();
            let before = target(|_| panic!("the old one was told"));
            RegisterDragDrop(window, &before).unwrap();
            assert!(RegisterDragDrop(window, &before).is_err(), "one at a time");
            assert!(super::super::install(window.0 as isize, |_| ()));
            assert!(RegisterDragDrop(window, &before).is_err(), "ours is there");
            RevokeDragDrop(window).unwrap();
            DestroyWindow(window).unwrap();
            OleUninitialize();
        }
    }
}
