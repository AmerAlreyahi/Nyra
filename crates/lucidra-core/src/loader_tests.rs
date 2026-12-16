// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

#[test]
fn nothing_to_try_is_an_empty_list_and_a_missing_absolute_path_is_skipped() {
    let r: Result<(), String> = load(&[], |_, _| Ok(()));
    assert_eq!(r, Err(String::new()));
    let gone = std::env::temp_dir().join("lucidra-no-such-library.so");
    let r: Result<(), String> = load(&[gone], |_, _| Ok(()));
    assert_eq!(r, Err(String::new()));
}

#[test]
fn a_candidate_that_does_not_load_is_listed_and_the_next_is_tried() {
    let name = if cfg!(windows) {
        "no-such-lucidra-lib.dll"
    } else {
        "libno-such-lucidra-lib.so"
    };
    let r: Result<(), String> = load(&[PathBuf::from(name), PathBuf::from(name)], |_, _| Ok(()));
    let tried = r.unwrap_err();
    assert_eq!(tried.lines().count(), 2, "{tried}");
    assert!(tried.contains(name));
}

#[test]
fn a_library_the_resolver_refuses_is_listed_too() {
    // the C library of the platform loads; the resolver says no
    let name = if cfg!(windows) {
        "kernel32.dll"
    } else if cfg!(target_os = "macos") {
        "libSystem.B.dylib"
    } else {
        "libc.so.6"
    };
    let r: Result<(), String> = load(&[PathBuf::from(name)], |lib, _| {
        // SAFETY: a symbol that is not there, looked up and dropped.
        unsafe { lib.get::<unsafe extern "C" fn()>(b"lucidra_no_such_symbol\0") }.map(|_| ())
    });
    assert!(r.unwrap_err().contains(name));
}

#[test]
fn an_empty_variable_is_no_override() {
    // SAFETY: a variable only this test reads.
    unsafe { std::env::set_var("LUCIDRA_TEST_LOADER_VAR", "") };
    assert_eq!(env_candidate("LUCIDRA_TEST_LOADER_VAR"), None);
    // SAFETY: as above.
    unsafe { std::env::set_var("LUCIDRA_TEST_LOADER_VAR", "/x/y") };
    assert_eq!(
        env_candidate("LUCIDRA_TEST_LOADER_VAR"),
        Some(PathBuf::from("/x/y"))
    );
    assert_eq!(env_candidate("LUCIDRA_TEST_LOADER_UNSET"), None);
}

#[test]
fn a_failed_load_is_not_kept_and_a_success_is_loaded_once() {
    static SLOT: Mutex<Option<&'static u32>> = Mutex::new(None);
    let fail = |why: &'static str| move || Err::<u32, &str>(why);
    assert_eq!(keep(&SLOT, fail("not installed")), Err("not installed"));
    // a typed failure (libmpv's too-old library) is not kept either
    assert_eq!(keep(&SLOT, fail("too old")), Err("too old"));
    // installed meanwhile: found without a restart
    assert_eq!(keep(&SLOT, || Ok::<u32, &str>(7)), Ok(&7));
    // kept: not loaded again
    assert_eq!(keep(&SLOT, fail("never asked")), Ok(&7));
}
