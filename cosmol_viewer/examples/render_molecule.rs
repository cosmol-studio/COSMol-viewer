use cosmol_viewer::{BallAndStick, Scene};
use cosmolkit::Molecule;

pub fn build_scene(sdf: &str) -> Result<Scene, Box<dyn std::error::Error>> {
    let mol = Molecule::from_sdf(sdf)?;

    let mut scene = Scene::new();

    scene.set(
        "mol",
        (&mol, BallAndStick::default().silhouettes("#050505", 3.0)),
    )?;
    scene.recenter_on(&mol)?;
    scene.set_camera_view(-65.0, 15.0, -25.0, 32.0, [0.0; 3], 18.0);
    scene.set_auto_rotate(true, 20.0);
    Ok(scene)
}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use cosmol_viewer::{ImageRenderer, Viewer};
    cosmol_viewer_core::register_render();
    let scene = build_scene(include_str!("6fi1_ligand.sdf"))?;
    ImageRenderer::save_png(&scene, "render_molecule.png", 1200, 900)?;

    let viewer = Viewer::show(&scene, 800.0, 600.0)?;

    viewer.keep_alive()?;

    Ok(())
}
