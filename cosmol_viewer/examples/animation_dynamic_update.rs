use cosmol_viewer::{Scene, shapes::Sphere};
use std::f32::consts::PI;

pub fn frame(elapsed: f32) -> Result<Scene, Box<dyn std::error::Error>> {
    let mut scene = Scene::new();
    scene.set_scale(2.0);
    let t = elapsed * 0.4 * PI;

    for (i, id) in ["a", "b", "c", "d", "e", "f"].iter().enumerate() {
        let phase = i as f32 * PI / 3.0;
        let theta = t + phase;

        let x = 1.5 * f32::cos(theta);
        let y = 0.8 * f32::sin(theta);
        let z = 0.5 * f32::sin(theta * 2.0);

        let radius = 0.3 + 0.15 * f32::sin(theta * 1.5);

        let r = 0.5 + 0.5 * f32::sin(theta);
        let g = 0.5 + 0.5 * f32::cos(theta);
        let b = 1.0 - r;

        let sphere = Sphere::new([x, y, z], radius).color([
            (r * 256.0) as u8,
            (g * 256.0) as u8,
            (b * 256.0) as u8,
        ]);
        scene.set(*id, sphere)?;
    }

    Ok(scene)
}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use std::{
        thread,
        time::{Duration, Instant},
    };
    cosmol_viewer_core::register_render();
    let viewer = cosmol_viewer::Viewer::show(&frame(0.)?, 800., 600.)?;
    viewer.show_fps(true);
    let start = Instant::now();
    while viewer.is_open() {
        viewer.update(&frame(start.elapsed().as_secs_f32())?);
        thread::sleep(Duration::from_millis(5));
    }
    Ok(())
}
