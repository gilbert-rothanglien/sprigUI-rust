#![cfg(any(
    feature = "motion-physics",
    feature = "motion-sequence",
    feature = "motion-scroll"
))]
use super::*;

fn clip() -> Timeline {
    Timeline::new().to(".a", Tween::new().duration(1.).x(20.))
}
fn bind(t: Timeline) -> Playback {
    t.bind(1, |_, _| true).unwrap()
}

#[cfg(feature = "motion-sequence")]
#[test]
fn child_offsets_labels_and_validation() {
    let t = Timeline::new()
        .stagger(".a", 0.1, Tween::new().x(4.).duration(1.))
        .label("tiles")
        .nest_at(
            0.25,
            Timeline::new()
                .at(0.25, ".a", Tween::new().y(8.).duration(0.5))
                .label("child"),
        )
        .nest(clip().label("out"));
    let mut p = t.bind(3, |_, _| true).unwrap();
    assert_eq!(p.label_time("tiles"), Some(1.2));
    assert_eq!(p.label_time("out"), Some(2.2));
    assert!(p.seek_label("child"));
    assert_eq!(p.position(), 1.);
    assert_eq!(p.values[2][Y], 8.);
    assert!(!p.seek_label("missing"));
    for t in [
        clip().label("x").label("x"),
        clip().label_at("end", 9.),
        clip().nest(clip().forever()),
        clip().nest_at(-1., clip()),
    ] {
        assert!(t.bind(1, |_, _| true).is_err())
    }
}

#[cfg(feature = "motion-sequence")]
#[test]
fn callbacks_cross_passes_and_ignore_seeks() {
    use std::{cell::RefCell, rc::Rc};
    let log = Rc::new(RefCell::new(vec![]));
    let cue = |id| {
        let log = log.clone();
        move |forward| log.borrow_mut().push((id, forward))
    };
    let mut p = bind(
        clip()
            .call_at(0., cue(0))
            .call_at(0.5, cue(1))
            .call(cue(2))
            .repeat(1)
            .yoyo(true),
    );
    p.seek(1.);
    p.restart();
    p.advance(Duration::from_millis(500));
    p.advance(Duration::from_millis(1500));
    assert_eq!(
        *log.borrow(),
        [(0, true), (1, true), (2, true), (1, false), (0, false)]
    );
    log.borrow_mut().clear();
    p.reverse();
    p.advance(Duration::from_secs(2));
    assert_eq!(
        *log.borrow(),
        [(0, true), (1, true), (2, true), (1, false), (0, false)]
    );
    log.borrow_mut().clear();
    let mut p = bind(clip().call_at(0.2, cue(3)).call_at(0.7, cue(4)).forever());
    p.reverse();
    p.advance(Duration::from_millis(2200));
    assert_eq!(
        *log.borrow(),
        [(4, false), (3, false), (4, false), (3, false)]
    );
}

#[cfg(feature = "motion-physics")]
#[test]
fn spring_damping_and_path_seek() {
    let response = |damping| {
        Ease::Spring {
            cycles: 2.,
            damping,
        }
        .sample(0.25)
    };
    assert!(response(0.3) > 1. && response(1.) < 1. && response(2.) < response(1.));
    let mut p = bind(
        clip().to(
            ".a",
            Tween::new()
                .path([20., 40.], [40., 40.], [40., 0.])
                .duration(1.),
        ),
    );
    p.seek(1.5);
    assert_eq!(&p.values[0][..2], &[30., 30.]);
    p.seek(2.);
    assert_eq!(&p.values[0][..2], &[40., 0.]);
    p.seek(1.5);
    assert_eq!(&p.values[0][..2], &[30., 30.]);
    for tween in [
        Tween::new().x(5.).ease(Ease::Spring {
            cycles: 1.,
            damping: -1.,
        }),
        Tween::new().path([0., 0.], [f32::NAN, 0.], [2., 3.]),
    ] {
        assert!(clip().to(".a", tween).bind(1, |_, _| true).is_err());
    }
}
#[cfg(feature = "motion-scroll")]
#[test]
fn scrub_clamps_and_pauses() {
    use crate::motion::ScrollTrigger;
    assert!(ScrollTrigger::new(0., 0.).is_none());
    let trigger = ScrollTrigger::new(200., 100.).unwrap();
    let mut p = bind(clip().forever());
    p.play();
    assert!(trigger.scrub(&mut p, 150.));
    assert!(!p.is_playing());
    assert_eq!(p.values[0][X], 10.);
    assert!(!trigger.scrub(&mut p, 150.));
    trigger.scrub(&mut p, 50.);
    assert_eq!(p.values[0][X], 20.);
    trigger.scrub(&mut p, 300.);
    assert_eq!(p.values[0][X], 0.);
}
