// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-EX-1: every exit animation keeps the frame clock subscribed, with an intermediate opacity on
//! each frame, until it reaches 0 (owner report: the song view froze half-transparent when the
//! back arrow closed it, then vanished at once).
use super::*;
use std::time::Instant;

fn gpu_timing() {
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::glass::assume_hardware();
    lucidra_kit::motion::set_reduced(false);
}

/// Ticks at 16 ms from `from` while `alpha` says the copy is on screen: the clock is wanted on
/// every frame (`animating`, which `subscription` reads), the opacity takes intermediate values
/// and only goes down; then it is 0 and the clock is off. The frames it showed.
fn assert_fades_out(
    s: &mut State,
    from: Instant,
    what: &str,
    alpha: impl Fn(&State) -> f32,
) -> usize {
    assert!(alpha(s) > 0.9, "{what}: starts opaque ({})", alpha(s));
    assert!(
        s.animating(),
        "{what}: the clock is wanted from the first frame"
    );
    let (mut last, mut mid) = (alpha(s), 0);
    for i in 1..=120u64 {
        let _ = s.update(Message::Tick(from + Duration::from_millis(i * 16)));
        let a = alpha(s);
        if a > 0.0 {
            assert!(
                s.animating(),
                "{what}: frame {i} is at {a} and the clock is off"
            );
            assert!(a < last, "{what}: frame {i}: {a} did not fall from {last}");
            mid += usize::from(a < 1.0);
        } else {
            assert!(
                !s.animating(),
                "{what}: gone, the clock is off (idle costs nothing)"
            );
            assert!(mid >= 4, "{what}: only {mid} intermediate frames");
            return mid;
        }
        last = a;
    }
    panic!("{what}: still at {last} after 120 frames");
}

fn song_stage(panel: bool) -> State {
    use crate::player::Track;
    let mut s = State::new(Settings::default());
    s.settings.player.panel = panel;
    s.window_size = iced::Size::new(1280.0, 800.0);
    s.player
        .queue
        .add(["/m/a.flac", "/m/b.flac"].map(|p| Track::new(p.into())));
    s.player.queue.set_current(0);
    let _ = s.update(Message::Go(Route::Music));
    let _ = s.update(Message::Current(current::Msg::Toggle));
    // (a frame as the stage opens: its grow begins there, AC-OL-4)
    let _ = s.update(Message::Tick(s.now));
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    assert!(!s.animating());
    s
}

/// The back arrow (and Esc, and the ⌄): the song stage folds into the pill as a fading copy.
#[test]
fn ac_ex_1_the_song_stage_exit_fades_through_every_frame() {
    gpu_timing();
    for panel in [false, true] {
        let mut s = song_stage(panel);
        let _ = s.update(Message::Current(current::Msg::Collapse));
        let from = s.now;
        assert_fades_out(&mut s, from, "song stage", |s| {
            crate::fades::Fades::alpha(&s.fades.stage_out, false)
        });
    }
}

/// Real time, with the pointer moving between the frames (messages other than ticks must not end
/// or freeze the fade).
#[test]
fn ac_ex_1_other_messages_between_frames_do_not_freeze_the_exit() {
    gpu_timing();
    let mut s = song_stage(true);
    let _ = s.update(Message::Current(current::Msg::Over(
        current::region::CONTROLS,
        true,
    )));
    let _ = s.update(Message::Current(current::Msg::Over(
        current::region::CONTROLS,
        false,
    )));
    let _ = s.update(Message::Current(current::Msg::Collapse));
    let t0 = Instant::now();
    let mut last = 1.1;
    for i in 0..20 {
        std::thread::sleep(Duration::from_millis(16));
        let at = iced::Point::new(10.0 + i as f32, 20.0);
        let _ = s.update(Message::Current(current::Msg::Moved(at)));
        let _ = s.update(Message::Tick(Instant::now()));
        let a = crate::fades::Fades::alpha(&s.fades.stage_out, false);
        if a > 0.0 {
            assert!(
                s.animating(),
                "{} ms: at {a}, clock off",
                t0.elapsed().as_millis()
            );
            assert!(a <= last, "{a} rose over {last}");
        }
        last = a;
    }
    assert_eq!(last, 0.0, "gone within 320 ms");
}

/// A dialog closing leaves as a copy: the same rule.
#[test]
fn ac_ex_1_the_dialog_exit_fades_through_every_frame() {
    gpu_timing();
    let mut s = State::new(Settings::default());
    s.window_size = iced::Size::new(1280.0, 800.0);
    let _ = s.update(Message::ToggleShortcuts);
    std::thread::sleep(Duration::from_millis(400));
    let _ = s.update(Message::Tick(Instant::now()));
    assert!(!s.animating());
    let _ = s.update(Message::ToggleShortcuts);
    assert!(s.modal == Modal::None);
    let from = s.now;
    assert_fades_out(&mut s, from, "dialog", |s| {
        crate::fades::Fades::alpha(&s.fades.dialog, false)
    });
}

/// The floating player's × leaves as a drawn copy: the same rule.
#[test]
fn ac_ex_1_the_floating_player_exit_fades_through_every_frame() {
    use crate::player::Track;
    gpu_timing();
    let mut s = State::new(Settings::default());
    s.window_size = iced::Size::new(1280.0, 800.0);
    s.player.queue.add([Track::new("/m/a.flac".into())]);
    s.player.queue.set_current(0);
    let _ = s.update(Message::Tick(Instant::now()));
    std::thread::sleep(Duration::from_millis(500));
    let _ = s.update(Message::Tick(Instant::now()));
    assert!(!s.animating());
    let _ = s.update(Message::Current(current::Msg::Press(
        lucidra_kit::float_player::Press::Stop,
    )));
    let from = s.now;
    assert_fades_out(&mut s, from, "floating player", |s| {
        s.current.exit.alpha(s.now)
    });
}
