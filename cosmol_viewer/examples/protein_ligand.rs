use cosmol_viewer::{BallAndStick, Cartoon, Scene};
use cosmolkit as ck;

pub fn build_scene(cif: &str, sdf: &str) -> Result<Scene, Box<dyn std::error::Error>> {
    let prot = ck::Protein::from_mmcif(cif)?;
    let ligand = ck::Molecule::from_sdf(sdf)?;

    let mut scene = Scene::new();
    scene.set("prot", (&prot, Cartoon::default().rainbow_residues()))?;
    scene.set(
        "ligand",
        (&ligand, BallAndStick::default().silhouettes("#EEEEEE", 4.0)),
    )?;
    scene.recenter_on(&ligand)?;
    scene.set_background_color("#021529");
    scene.set_camera_view(-72.0, -19.0, 13.0, 35.0, [0.0, 0.8, 0.0], 18.0);
    Ok(scene)
}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use cosmol_viewer::{ImageRenderer, Viewer};
    cosmol_viewer_core::register_render();
    let scene = build_scene(include_str!("6fi1.cif"), include_str!("6fi1_ligand.sdf"))?;
    ImageRenderer::save_png(&scene, "protein_ligand.png", 1200, 900)?;

    let viewer = Viewer::show(&scene, 800.0, 600.0)?;

    viewer.show_fps(true);
    viewer.show_camera_parameters(true);
    viewer.keep_alive()?;

    Ok(())
}
