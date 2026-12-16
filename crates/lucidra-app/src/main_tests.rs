// SPDX-License-Identifier: GPL-3.0-or-later
#[test]
fn breaker9_the_video_self_test_finishes_any_length_and_refuses_a_folder() {
    assert_eq!(super::near_end(Some(120.0)), Some(115.0));
    assert_eq!(super::near_end(Some(36_000.0)), Some(35_995.0));
    assert_eq!(super::near_end(Some(10.0)), None);
    assert_eq!(super::near_end(None), None);
    assert!(super::regular_file(&std::env::temp_dir()).is_err());
    assert!(super::regular_file(std::path::Path::new("/no/such/film.mkv")).is_err());
    let f = std::env::temp_dir().join(format!("lucidra-st-{}.mkv", std::process::id()));
    std::fs::write(&f, b"x").unwrap();
    assert!(super::regular_file(&f).is_ok());
    let _ = std::fs::remove_file(&f);
}

#[test]
fn s5_a_relative_path_is_made_absolute() {
    let p = super::absolute(std::ffi::OsStr::new("photo.jpg"));
    assert!(p.is_absolute());
    assert_eq!(p, std::env::current_dir().unwrap().join("photo.jpg"));
    let abs = std::env::temp_dir().join("x.jpg");
    assert_eq!(super::absolute(abs.as_os_str()), abs);
}
