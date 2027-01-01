use cosmol_viewer_core::{
    Antialiasing, ImageOptions, ImageBackground, ImageRenderer,
    scene::{Multishadow, Scene, Silhouettes},
    selection::select,
    shapes::{Sphere, Stick},
    styles::{BallAndStick, Cartoon, Surface},
    utils::Color,
};

#[test]
fn image_options_reject_invalid_quality_and_dimensions_without_gl() {
    for samples in [0, 1, 3, 17, 255] {
        assert!(Antialiasing::msaa(samples).is_err());
    }
    for scale in [0, 1, 5, 255] {
        assert!(Antialiasing::supersampling(scale).is_err());
    }
    let scene = Scene::new();
    for options in [
        ImageOptions::new(0, 32),
        ImageOptions::new(u32::MAX, 32).antialiasing(Antialiasing::Supersampling { scale: 2 }),
        ImageOptions::new(32, 32).antialiasing(Antialiasing::Msaa { samples: 3 }),
    ] {
        assert!(scene.to_png(&options).is_err());
    }
}

#[test]
#[ignore = "requires an available OpenGL backend"]
fn supersampled_scene_exports_preserve_size_alpha_and_quality() {
    let mut scene = Scene::new();
    scene.add(Sphere::new([0., 0., 0.], 1.)).unwrap();
    let plain = ImageOptions::new(96, 80).background(ImageBackground::Transparent)
        .antialiasing(Antialiasing::None);
    let supersampled = plain.clone().antialiasing(Antialiasing::supersampling(2).unwrap());
    let base = ImageRenderer::render_options(&scene, &plain).unwrap();
    let image = ImageRenderer::render_options(&scene, &supersampled).unwrap();
    assert_eq!(image.dimensions(), (96, 80));
    assert_eq!(image.get_pixel(0, 0).0, [0, 0, 0, 0]);
    assert_ne!(image, base);
    assert!(image.pixels().any(|p| p[3] > 0 && p[3] < 255));
    let png = scene.to_png(&supersampled).unwrap();
    assert_eq!(image::load_from_memory(&png).unwrap().to_rgba8(), image);
    let path = std::env::temp_dir().join(format!("viewer-quality-{}.png", std::process::id()));
    scene.save_image(&path, &supersampled).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), png);
    std::fs::remove_file(path).unwrap();
    scene.set_silhouettes(Some(Silhouettes { width: 2., ..Default::default() })).unwrap();
    assert!(scene.to_png(&plain.clone().antialiasing(Antialiasing::msaa(4).unwrap())).is_ok());
    assert!(scene.to_png(&supersampled).is_ok());
}

#[test]
fn rejects_zero_dimensions_before_initializing_gl() {
    let scene = Scene::new();
    for (width, height) in [(0, 32), (32, 0), (0, 0)] {
        let err = ImageRenderer::render(&scene, width, height).unwrap_err();
        assert_eq!(err, "width and height must be non-zero");
    }
}

#[test]
#[ignore = "requires an available OpenGL backend"]
fn point_depth_cue_render_is_independent_of_bounds_camera_distance_and_scale() {
    let point = glam::Vec3::new(12.5, 23.8, 35.6);
    let mut scene = Scene::new();
    scene.set_background_color([0; 3]);
    scene.set_lighting(1., 0., 0., 1., glam::Vec3::ONE);
    scene.recenter(point.to_array());
    scene.set_camera_view(0., 0., 0., 20., [0.; 3], 38.);
    scene.set_orthographic(true, Some(3.)).unwrap();
    scene.set_depth_cue(true);
    scene.set_depth_cue_relative_to(point.to_array(), 0., 20.).unwrap();
    scene.add(Sphere::new((point + glam::Vec3::new(-0.8, 0., 0.)).to_array(), 0.4).color([255; 3])).unwrap();
    scene.add(Sphere::new((point + glam::Vec3::new(0.8, 0., -10.)).to_array(), 0.4).color([255; 3])).unwrap();
    let options = ImageOptions::new(193, 129).antialiasing(Antialiasing::None);
    let render = |scene: &Scene| ImageRenderer::render_options(scene, &options).unwrap();
    let baseline = render(&scene);
    let near = *baseline.get_pixel(62, 64);
    let far = *baseline.get_pixel(131, 64);
    assert!(near[0] > 245, "near sphere should keep its original color: {near:?}");
    assert!((120..145).contains(&far[0]), "far sphere should be about half faded: {far:?}");
    scene.add(Sphere::new([1000.; 3], 1.)).unwrap();
    for scale in [0.5, 1., 2.] {
        scene.set_scale(scale);
        scene.set_orthographic(true, Some(3. * scale)).unwrap();
        for distance in [20., 40.] {
            scene.set_camera_distance(distance);
            let image = render(&scene);
            for (x, expected) in [(62, near), (131, far)] {
                let pixel = image.get_pixel(x, 64);
                for channel in 0..4 {
                    assert!(pixel[channel].abs_diff(expected[channel]) <= 2,
                        "scale={scale}, distance={distance}, x={x}: {pixel:?} != {expected:?}");
                }
            }
        }
    }
}

#[test]
#[ignore = "requires an available OpenGL backend"]
fn msaa_antialiases_geometry_and_global_or_scoped_silhouettes() {
    let settings = Silhouettes {
        color: Color::from([255, 0, 255]).0,
        width: 3.,
        ..Default::default()
    };
    let plain = ImageOptions::new(128, 96)
        .background(ImageBackground::Transparent)
        .antialiasing(Antialiasing::None);
    let msaa = plain.clone().antialiasing(Antialiasing::msaa(4).unwrap());
    for (scoped, opacity) in [(false, 1.), (true, 1.), (false, 0.45), (true, 0.45)] {
        let mut scene = Scene::new();
        scene.set_camera_view(17., 11., 0., 8., [0.; 3], 38.);
        scene.set_lighting(1., 0., 0., 1., Color::from([255; 3]).0);
        let sphere = Sphere::new([0.; 3], 1.).color([255; 3]).opacity(opacity);
        scene
            .add(if scoped {
                sphere.silhouettes([255, 0, 255], 3.)
            } else {
                sphere.into()
            })
            .unwrap();
        if !scoped {
            scene.set_silhouettes(Some(settings)).unwrap();
        }
        let single = ImageRenderer::render_options(&scene, &plain).unwrap();
        let sampled = ImageRenderer::render_options(&scene, &msaa).unwrap();
        let partial_ink = |image: &image::RgbaImage| {
            image
                .pixels()
                .filter(|p| p[0] > 240 && p[1] < 15 && p[2] > 240 && p[3] > 0 && p[3] < 255)
                .count()
        };
        assert_eq!(partial_ink(&single), 0);
        assert!(
            partial_ink(&sampled) > 10,
            "scoped={scoped}, opacity={opacity}: contour lost MSAA coverage"
        );
        assert_ne!(sampled, single);
        assert_eq!(sampled.get_pixel(0, 0).0, [0; 4]);
    }

    // A zero-width override still leaves geometry multisampled.
    let mut scene = Scene::new();
    scene
        .add(Sphere::new([0.; 3], 1.).silhouettes([255, 0, 255], 0.))
        .unwrap();
    let single = ImageRenderer::render_options(&scene, &plain).unwrap();
    let sampled = ImageRenderer::render_options(&scene, &msaa).unwrap();
    assert!(single.pixels().all(|p| p[3] == 0 || p[3] == 255));
    assert!(sampled.pixels().any(|p| p[3] > 0 && p[3] < 255));
}

// Requires an OpenGL-capable device/driver. Run explicitly with:
// cargo test -p cosmol_viewer_core --test offscreen -- --ignored --nocapture

#[test]
#[ignore = "requires an available OpenGL backend"]
fn renders_repeatedly_with_background_alpha_and_png_encoding() {
    let molecule = cosmolkit::Molecule::from_sdf(include_str!(
        "../../../cosmol_viewer/examples/6fi1_ligand.sdf"
    ))
    .unwrap();
    let mut scene = Scene::new();
    scene
        .set(
            "molecule",
            (
                &select(&molecule).atoms(),
                BallAndStick::default().silhouettes("#050505", 2.0),
            ),
        )
        .unwrap();
    scene.recenter_on(&molecule).unwrap();
    let original_scene = serde_json::to_value(&scene).unwrap();

    // Recreate and destroy contexts on the same thread, with varying image sizes.
    for frame in 0..6 {
        let width = 193 + frame * 2;
        let height = 127 + frame * 2;
        let image = ImageRenderer::render_with_background(
            &scene,
            width,
            height,
            ImageBackground::Color([0.0, 1.0, 0.0, 1.0]),
        )
        .unwrap();
        assert_eq!(image.dimensions(), (width, height));
        assert_eq!(image.get_pixel(0, 0).0, [0, 255, 0, 255]);
        assert!(image.pixels().filter(|p| p.0 != [0, 255, 0, 255]).count() > 20);
        assert!(image.pixels().all(|p| p.0[3] == 255));
    }

    let transparent = ImageRenderer::render_with_background(
        &scene,
        193,
        127,
        ImageBackground::Color([0.0, 0.0, 0.0, 0.0]),
    )
    .unwrap();
    assert_eq!(transparent.get_pixel(0, 0).0, [0, 0, 0, 0]);
    assert!(transparent.pixels().any(|p| p.0[3] > 0));

    let png = ImageRenderer::render_png_bytes(&scene, 193, 127).unwrap();
    let decoded = image::load_from_memory(&png).unwrap();
    assert_eq!((decoded.width(), decoded.height()), (193, 127));
    assert_eq!(serde_json::to_value(&scene).unwrap(), original_scene);
}

fn translucent_scene() -> Scene {
    let mut scene = Scene::new();
    scene.set_depth_cue(false);
    scene
        .add(
            Sphere::new([0.0, 0.0, 0.0], 0.9)
                .color("#AABBE3")
                .opacity(0.45),
        )
        .unwrap();
    scene
        .add(Sphere::new([0.3, 0.0, -0.65], 0.55).color("#7292C7"))
        .unwrap();
    scene
}

#[test]
#[ignore = "requires an available OpenGL backend"]
fn transparent_export_composites_like_direct_opaque_rendering() {
    let scene = translucent_scene();
    let transparent = ImageRenderer::render_with_background(
        &scene,
        193,
        127,
        ImageBackground::Color([0.0, 0.0, 0.0, 0.0]),
    )
    .unwrap();
    assert!(
        transparent
            .pixels()
            .any(|pixel| pixel[3] > 0 && pixel[3] < 255)
    );
    assert!(transparent.pixels().any(|pixel| pixel[3] == 255));
    for background in [
        [1.0, 1.0, 1.0, 1.0],
        [0.0, 0.0, 0.0, 1.0],
        [0.2, 0.6, 0.8, 1.0],
    ] {
        let direct = ImageRenderer::render_with_background(
            &scene,
            193,
            127,
            ImageBackground::Color(background),
        )
        .unwrap();
        let mut max_error = 0.0_f32;
        let mut total_error = 0.0;
        for (transparent, opaque) in transparent.pixels().zip(direct.pixels()) {
            assert_eq!(opaque[3], 255);
            let alpha = f32::from(transparent[3]) / 255.0;
            for channel in 0..3 {
                let composited = f32::from(transparent[channel]) * alpha
                    + background[channel] * 255.0 * (1.0 - alpha);
                let error = (composited - f32::from(opaque[channel])).abs();
                max_error = max_error.max(error);
                total_error += error;
            }
        }
        let mean_error = total_error / (193.0 * 127.0 * 3.0);
        assert!(
            max_error <= 3.0 && mean_error < 0.5,
            "background={background:?}: max={max_error}, mean={mean_error}"
        );
    }
    let bytes = ImageRenderer::render_png_bytes_with_background(
        &scene,
        193,
        127,
        ImageBackground::Color([0.0, 0.0, 0.0, 0.0]),
    )
    .unwrap();
    assert_eq!(
        image::load_from_memory(&bytes).unwrap().to_rgba8(),
        transparent
    );

    // Scene-selected transparency must use the same output conversion.
    let mut scene = scene;
    scene.set_transparent_background(true);
    assert_eq!(
        ImageRenderer::render(&scene, 193, 127).unwrap(),
        transparent
    );
}

#[test]
#[ignore = "requires an available OpenGL backend"]
fn translucent_colored_background_is_premultiplied_before_blending() {
    let scene = translucent_scene();
    let background = [0.8, 0.4, 0.2, 0.5];
    let transparent = ImageRenderer::render_with_background(
        &scene,
        193,
        127,
        ImageBackground::Color([0.0, 0.0, 0.0, 0.0]),
    )
    .unwrap();
    let colored =
        ImageRenderer::render_with_background(&scene, 193, 127, ImageBackground::Color(background))
            .unwrap();
    for (foreground, result) in transparent.pixels().zip(colored.pixels()) {
        let foreground_alpha = f32::from(foreground[3]) / 255.0;
        let result_alpha = f32::from(result[3]) / 255.0;
        let expected_alpha = foreground_alpha + background[3] * (1.0 - foreground_alpha);
        assert!((result_alpha - expected_alpha).abs() <= 2.0 / 255.0);
        for channel in 0..3 {
            let expected_premultiplied = f32::from(foreground[channel]) * foreground_alpha
                + background[channel] * 255.0 * background[3] * (1.0 - foreground_alpha);
            let actual_premultiplied = f32::from(result[channel]) * result_alpha;
            assert!(
                (actual_premultiplied - expected_premultiplied).abs() <= 3.0,
                "foreground={foreground:?}, result={result:?}, channel={channel}"
            );
        }
    }
    // The caller's straight-alpha background color is recovered at empty pixels.
    for (actual, expected) in colored
        .get_pixel(0, 0)
        .0
        .into_iter()
        .zip([204_i16, 102, 51, 128])
    {
        assert!((i16::from(actual) - expected).abs() <= 2);
    }
}

#[test]
#[ignore = "requires an available OpenGL backend"]
fn renders_ck_protein_ligand_after_geometry_only_transport() {
    let protein =
        cosmolkit::Protein::from_mmcif(include_str!("../../../cosmol_viewer/examples/6fi1.cif"))
            .unwrap();
    let ligand = cosmolkit::Molecule::from_sdf(include_str!(
        "../../../cosmol_viewer/examples/6fi1_ligand.sdf"
    ))
    .unwrap();
    let mut scene = Scene::new();
    scene
        .add((
            &select(&protein).residues(),
            cosmol_viewer_core::styles::Cartoon::default().rainbow_residues(),
        ))
        .unwrap();
    scene
        .set(
            "ligand",
            (
                &select(&ligand).atoms(),
                BallAndStick::default().silhouettes("#EEEEEE", 1.0),
            ),
        )
        .unwrap();
    scene.recenter_on(&ligand).unwrap();
    let wire = postcard::to_allocvec(&scene).unwrap();
    let received: Scene = postcard::from_bytes(&wire).unwrap();
    let image = ImageRenderer::render_with_background(
        &received,
        193,
        127,
        ImageBackground::Color([0.0, 1.0, 0.0, 1.0]),
    )
    .unwrap();
    assert!(image.pixels().filter(|p| p.0 != [0, 255, 0, 255]).count() > 100);
    assert!(image.pixels().all(|p| p.0[3] == 255));
}

#[test]
#[ignore = "requires an available OpenGL backend"]
fn uniform_silhouette_matches_scoped_ownership_at_fractional_widths() {
    for antialiasing in [Antialiasing::None, Antialiasing::msaa(4).unwrap()] {
        let options = ImageOptions::new(129, 97)
            .background(ImageBackground::Transparent)
            .antialiasing(antialiasing);
        for (width, depth_jump, opacity) in [
            (1.0, 0.00001, 1.0),
            (1.3, 0.03, 0.45),
            (4.0, 1.0, 1.0),
            (4.5, 0.00001, 0.45),
        ] {
            let mut scene = Scene::new();
            scene.set_camera_view(17., 11., 0., 8., [0.; 3], 38.);
            scene.set_lighting(1., 0., 0., 1., glam::Vec3::ONE);
            scene
                .set_silhouettes(Some(Silhouettes {
                    color: Color::from([255, 0, 255]).0,
                    width,
                    depth_jump,
                }))
                .unwrap();
            scene
                .add(Sphere::new([0.; 3], 1.).color([255; 3]).opacity(opacity))
                .unwrap();
            let uniform = ImageRenderer::render_options(&scene, &options).unwrap();
            // An invisible, contained shape forces scoped ownership without changing
            // visible geometry, scene bounds, or the sphere's effective style.
            scene
                .add(
                    Sphere::new([0.; 3], 0.1)
                        .opacity(0.)
                        .silhouettes([0, 255, 0], 0.),
                )
                .unwrap();
            let scoped = ImageRenderer::render_options(&scene, &options).unwrap();
            assert!(
                uniform == scoped,
                "width={width}, jump={depth_jump}, opacity={opacity}"
            );
        }
    }
}

#[test]
#[ignore = "requires an available OpenGL backend"]
fn mixed_silhouette_depth_thresholds_preserve_each_shapes_edges() {
    let ink = Color::from([255, 0, 255]).0;
    let low = Silhouettes {
        color: ink,
        width: 3.,
        depth_jump: 0.00001,
    };
    let high = Silhouettes {
        depth_jump: 1.,
        ..low
    };
    let mut scene = Scene::new();
    scene.set_camera_view(0., 0., 0., 8., [0.; 3], 38.);
    scene.set_lighting(1., 0., 0., 1., glam::Vec3::ONE);
    scene.set_silhouettes(Some(low)).unwrap();
    scene
        .add(Sphere::new([-1.4, 0., 0.], 1.).color([255; 3]))
        .unwrap();
    let right = Sphere::new([1.4, 0., 0.], 1.).color([255; 3]);
    scene.set("right", right).unwrap();
    let options = ImageOptions::new(257, 193).antialiasing(Antialiasing::msaa(4).unwrap());
    let baseline = ImageRenderer::render_options(&scene, &options).unwrap();
    scene
        .set(
            "right",
            cosmol_viewer_core::utils::Shape::Sphere(right).with_silhouettes(high),
        )
        .unwrap();
    let mixed = ImageRenderer::render_options(&scene, &options).unwrap();
    assert!(
        baseline != mixed,
        "the higher threshold must suppress some right-hand edges"
    );
    assert!(
        baseline
            .enumerate_pixels()
            .filter(|(x, _, _)| *x < 128)
            .all(|(x, y, pixel)| pixel == mixed.get_pixel(x, y)),
        "the left sphere must retain its smaller depth threshold"
    );
}

#[test]
#[ignore = "requires an available OpenGL backend"]
fn silhouettes_follow_visible_geometry_across_all_draw_passes() {
    let protein =
        cosmolkit::Protein::from_mmcif(include_str!("../../../cosmol_viewer/examples/6fi1.cif"))
            .unwrap();
    let selector = select(&protein);
    let ink = [220, 17, 155];
    let settings = Silhouettes {
        color: Color::from(ink).0,
        ..Silhouettes::default()
    };
    let count_edges = |scene: &Scene| {
        let image = ImageRenderer::render(scene, 240, 200).unwrap();
        image
            .pixels()
            .filter(|pixel| pixel.0 == [ink[0], ink[1], ink[2], 255])
            .count()
    };

    let mut primitives = Scene::new();
    primitives.set_lighting(1., 0., 0., 1., glam::Vec3::ONE);
    primitives.set_background_color("#FFFFFF");
    primitives.set_silhouettes(Some(settings)).unwrap();
    primitives.add(Sphere::new([-1.6, 0.0, 0.0], 1.0).color("#FFFFFF")).unwrap();
    primitives
        .add(Stick::new([0.5, -1.2, 0.0], [2.5, 1.2, 0.0], 0.28).color("#FFFFFF"))
        .unwrap();
    // Adding geometry changes the fitted depth span. Measure each side
    // independently, including fractional coverage of the diagonal under MSAA.
    let combined = ImageRenderer::render(&primitives, 240, 200).unwrap();
    for side in [0..120, 120..240] {
        let coverage: f32 = combined.enumerate_pixels()
            .filter(|(x, _, _)| side.contains(x))
            .map(|(_, _, p)| f32::from(p[0].saturating_sub(p[1])) / f32::from(ink[0] - ink[1]))
            .sum();
        assert!(coverage > 32., "only {coverage} outline pixels in {side:?}");
    }

    let mut molecules = Scene::new();
    molecules.recenter_on(&protein).unwrap();
    molecules.set_scale(0.2);
    molecules
        .add((&protein, Cartoon::default().color("#B3B3B3")))
        .unwrap();
    assert_eq!(count_edges(&molecules), 0);
    molecules.set_silhouettes(Some(settings)).unwrap();
    assert!(count_edges(&molecules) > 300);
    molecules
        .add((&selector.atoms(), Surface::default().opacity(0.45)))
        .unwrap();
    assert!(count_edges(&molecules) > 100);
    molecules.set_silhouettes(None).unwrap();
    assert_eq!(count_edges(&molecules), 0);
}

#[test]
#[ignore = "requires an available OpenGL backend"]
fn shape_silhouettes_override_the_scene_default_and_respect_occlusion() {
    let red = [220, 17, 155];
    let green = [25, 161, 79];
    let left = Sphere::new([-1.6, 0.0, 0.0], 1.0);
    let mut scene = Scene::new();
    scene.set_camera_view(0.0, 0.0, 0.0, 8.0, [0.0; 3], 38.0);
    scene.set("left", left.silhouettes(red, 3.0)).unwrap();
    scene
        .set("right", Sphere::new([1.6, 0.0, 0.0], 1.0))
        .unwrap();
    let count = |image: &image::RgbaImage, color: [u8; 3], x: std::ops::Range<u32>| {
        image
            .enumerate_pixels()
            .filter(|(px, _, pixel)| {
                x.contains(px) && pixel.0 == [color[0], color[1], color[2], 255]
            })
            .count()
    };

    let local = ImageRenderer::render(&scene, 240, 180).unwrap();
    let left_edges = count(&local, red, 0..120);
    assert!(left_edges > 120);
    assert_eq!(count(&local, red, 120..240), 0);

    scene
        .set_silhouettes(Some(Silhouettes {
            color: Color::from(green).0,
            ..Silhouettes::default()
        }))
        .unwrap();
    let both = ImageRenderer::render(&scene, 240, 180).unwrap();
    assert_eq!(count(&both, red, 0..120), left_edges);
    assert_eq!(count(&both, green, 0..120), 0);
    assert!(count(&both, green, 120..240) > 32);

    scene.set("left", left.silhouettes(red, 0.0)).unwrap();
    let disabled = ImageRenderer::render(&scene, 240, 180).unwrap();
    assert_eq!(count(&disabled, red, 0..120), 0);
    assert_eq!(count(&disabled, green, 0..120), 0);

    scene.set_silhouettes(None).unwrap();
    scene
        .set("left", left.opacity(0.45).silhouettes(red, 3.0))
        .unwrap();
    let transparent = ImageRenderer::render(&scene, 240, 180).unwrap();
    assert!(count(&transparent, red, 0..120) > 120);
    assert_eq!(count(&transparent, red, 120..240), 0);

    scene.set("left", left.silhouettes(red, 3.0)).unwrap();
    scene.add(Sphere::new([-1.6, 0.0, 1.2], 1.4)).unwrap();
    let hidden = ImageRenderer::render(&scene, 240, 180).unwrap();
    assert_eq!(count(&hidden, red, 0..240), 0);
}

#[test]
#[ignore = "requires an available OpenGL backend"]
fn fitted_silhouettes_keep_flat_atom_outlines_stable_during_rotation() {
    let mut scene = Scene::new();
    scene.set_lighting(1., 0., 0., 1., glam::Vec3::ONE);
    for x in [-4., 0., 4.] {
        scene.add(Sphere::new([x, 0., 0.], 0.4).color("#FFFFFF")).unwrap();
    }
    let options = ImageOptions::new(600, 400).antialiasing(Antialiasing::None);
    for orthographic in [false, true] {
        scene.set_orthographic(orthographic, orthographic.then_some(8.)).unwrap();
        for angle in [0., 5., 15., 45.] {
            scene.set_camera_view(angle, 0., 0., 35., [0.; 3], 13.);
            scene.set_silhouettes(Some(Silhouettes {
                width: 3., ..Default::default()
            })).unwrap();
            let image = ImageRenderer::render_options(&scene, &options).unwrap();
            // The central sphere stays on axis. Count both sides separately
            // so extra dark pixels inside the curved atom cannot go unnoticed.
            for side in [260..300, 300..340] {
                let width = side.filter(|&x| image.get_pixel(x, 200)[0] < 128).count();
                assert_eq!(width, 3, "angle={angle}, orthographic={orthographic}");
            }
        }
    }
}

#[test]
#[ignore = "requires an available OpenGL backend"]
fn silhouette_width_is_measured_in_output_pixels() {
    let mut scene = Scene::new();
    scene.use_black_background();
    scene.set_lighting(1.0, 0.0, 0.0, 1.0, glam::Vec3::ONE);
    let ink = [255, 0, 255];
    let sphere = Sphere::new([0.0; 3], 1.0).color("#FFFFFF");
    let width = 4.5;
    scene.set("sphere", sphere).unwrap();
    scene
        .set_silhouettes(Some(Silhouettes {
            color: Color::from(ink).0,
            width,
            depth_jump: 1.0,
        }))
        .unwrap();

    let measure = |scene: &Scene, height: u32| {
        let image = ImageRenderer::render(scene, height, height).unwrap();
        (height / 2..height)
            .map(|x| {
                let [red, green, _, _] = image.get_pixel(x, height / 2).0;
                f32::from(red.saturating_sub(green)) / 255.0
            })
            .sum::<f32>()
    };
    for height in [100, 250, 500] {
        let actual = measure(&scene, height);
        assert!(
            (actual - width).abs() < 0.1,
            "{height}px image: measured a {actual}px outline, expected {width}px"
        );
    }
}

#[test]
#[ignore = "requires an available OpenGL backend"]
fn multishadow_darkens_the_contact_between_opaque_shapes() {
    let mut scene = Scene::new();
    scene.use_black_background();
    scene.set_lighting(1.0, 0.0, 0.0, 1.0, glam::Vec3::ONE);
    scene.set_camera_view(0.0, 0.0, 0.0, 7.0, [0.0; 3], 40.0);
    scene
        .add(Sphere::new([-1.0, 0.0, 0.0], 1.0).color("#E0E0E0"))
        .unwrap();
    let neighbour = Sphere::new([1.0, 0.0, 0.0], 1.0).color("#E0E0E0");
    scene.set("neighbour", neighbour).unwrap();
    let original = ImageRenderer::render(&scene, 256, 256).unwrap();
    scene
        .set_multishadow(Some(Multishadow { directions: 64 }))
        .unwrap();
    let shadowed = ImageRenderer::render(&scene, 256, 256).unwrap();
    scene.set("neighbour", neighbour.opacity(0.4)).unwrap();
    let transparent = ImageRenderer::render(&scene, 256, 256).unwrap();

    // Compare the same pixels of the left sphere, outside the neighbour's silhouette.
    let contact = |image: &image::RgbaImage| {
        (105..119)
            .flat_map(|x| (116..140).map(move |y| image.get_pixel(x, y).0[0] as f32))
            .sum::<f32>()
            / (14.0 * 24.0)
    };
    let original_contact = contact(&original);
    let shadowed_contact = contact(&shadowed);
    let transparent_contact = contact(&transparent);
    assert!(original_contact > 200.0);
    assert!(
        shadowed_contact < original_contact - 15.0,
        "{shadowed_contact} vs {original_contact}"
    );
    assert!(
        transparent_contact > shadowed_contact + 15.0,
        "{transparent_contact} vs {shadowed_contact}"
    );
}
