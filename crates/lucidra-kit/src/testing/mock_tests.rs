// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

#[test]
fn the_same_seed_paints_the_same_photo() {
    for scene in Scene::ALL {
        let a = rgba(scene, 48, 32, 3);
        assert_eq!(a, rgba(scene, 48, 32, 3), "{scene:?}");
        assert_ne!(a, rgba(scene, 48, 32, 4), "{scene:?}");
        assert_eq!(a.len(), 48 * 32 * 4);
    }
}
