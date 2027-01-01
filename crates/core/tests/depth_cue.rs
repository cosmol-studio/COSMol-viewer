use cosmol_viewer_core::scene::{DepthCueRange, Scene};

#[test]
fn point_range_switches_modes_and_rejects_invalid_changes_atomically() {
    let mut scene = Scene::new();
    let color = [40, 60, 80];
    scene.set_depth_cue_color(color);
    scene.set_scale(2.0 / 3.0);
    scene
        .set_depth_cue_relative_to([12.5, 23.8, 35.6], -5., 15.)
        .unwrap();
    assert!(!scene.depth_cue.enabled);
    let expected = scene.depth_cue;
    for (point, start, end) in [
        ([f32::NAN, 0., 0.], 0., 1.),
        ([0., f32::INFINITY, 0.], 0., 1.),
        ([0.; 3], f32::NEG_INFINITY, 1.),
        ([0.; 3], 0., f32::NAN),
        ([0.; 3], 5., 5.),
        ([0.; 3], 15., -5.),
    ] {
        assert!(scene.set_depth_cue_relative_to(point, start, end).is_err());
        assert_eq!(scene.depth_cue, expected);
    }
    scene.set_depth_cue(true);
    for relative in [true, false] {
        if !relative {
            scene.set_depth_cue_range(0.3, 1.);
        }
        let json = serde_json::to_string(&scene).unwrap();
        let restored: Scene = serde_json::from_str(&json).unwrap();
        assert_eq!(restored.depth_cue, scene.depth_cue);
        let bytes = postcard::to_allocvec(&scene).unwrap();
        let restored: Scene = postcard::from_bytes(&bytes).unwrap();
        assert_eq!(restored.depth_cue, scene.depth_cue);
    }
    assert_eq!(
        scene.depth_cue.range,
        DepthCueRange::SceneFraction {
            start: 0.3,
            end: 1.
        }
    );
    assert!(scene.depth_cue.enabled);
    assert_eq!(scene.depth_cue.color, expected.color);
}

#[test]
fn point_range_rejects_invalid_scale() {
    for scale in [0., -1., f32::NAN, f32::INFINITY] {
        let mut scene = Scene::new();
        scene.scale = scale;
        let before = scene.depth_cue;
        assert!(scene.set_depth_cue_relative_to([0.; 3], -5., 15.).is_err());
        assert_eq!(scene.depth_cue, before);
    }
}
