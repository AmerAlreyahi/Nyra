// SPDX-License-Identifier: GPL-3.0-or-later
use crate::settings::Settings;

fn read(text: &str) -> Settings {
    toml::from_str(text).unwrap()
}

#[test]
fn ac_onboard_1_a_file_without_the_section_reads_as_not_done() {
    let s = read("last_route = \"music\"\n");
    assert!(!s.onboarding.done && !s.onboarding.coach_seen);
    assert!(s.onboarding.declined.is_empty() && s.onboarding.last_seen_version.is_empty());
    // (the tagging spec's defaults)
    assert!(s.smart.categories && !s.smart.faces && !s.smart.background);
    assert!(s.general.update_check);
}

#[test]
fn ac_onboard_1_junk_reads_as_the_default_and_the_rest_counts() {
    let s = read(
        "[onboarding]\ndone = true\ncoach_seen = \"yes\"\ndeclined = [\"/a\", 3, \"/b\"]\nlast_seen_version = 4\n[smart]\ncategories = 1\nfaces = true\n",
    );
    assert!(s.onboarding.done && !s.onboarding.coach_seen);
    assert_eq!(s.onboarding.declined, ["/a", "/b"]);
    assert_eq!(s.onboarding.last_seen_version, "");
    assert!(s.smart.categories && s.smart.faces);
}

#[test]
fn ac_onboard_1_the_four_keys_and_the_smart_keys_round_trip() {
    let mut s = Settings::default();
    s.onboarding.done = true;
    s.onboarding.declined = vec!["/media/x".into()];
    s.onboarding.last_seen_version = "0.1.0".into();
    s.smart.background = true;
    let text = toml::to_string_pretty(&s).unwrap();
    assert!(text.contains("[onboarding]") && text.contains("[smart]"));
    assert_eq!(read(&text), s);
}
