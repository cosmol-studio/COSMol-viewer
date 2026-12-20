//! Render the 1IEP binding site with flat colors, silhouettes, and depth cueing.

use cosmol_viewer::{Cartoon, MoleculeColors, Scene, styles::Stick, utils::Color};
use cosmolkit::{Protein, SdfRecordStream};

pub fn build_scene(pdb: &str, sdf: &str) -> Result<Scene, Box<dyn std::error::Error>> {
    let protein = Protein::from_pdb(pdb)?;
    let poses = sdf.as_bytes();
    let crystal = SdfRecordStream::new(poses)
        .next()
        .ok_or("Missing the 1IEP crystal ligand")??;
    let ligand = crystal.molecule()?;
    let green = Color::from([165, 255, 161]);
    let colors = MoleculeColors::new([("C", green), ("N", [67, 93, 242].into()), ("O", green)])?;
    let outline = "#404040";

    let mut scene = Scene::new();
    let ribbon = Cartoon::default()
        .color("#74ACFF")
        .silhouettes(outline, 4.0);
    scene.set("receptor", (&protein, ribbon))?;
    let sticks = Stick::default()
        .show_bond_order(false)
        .scale(1.45)
        .colors(&colors)
        .silhouettes(outline, 4.0);
    scene.set("ligand", (ligand, sticks))?;
    scene.recenter_on(ligand)?;
    scene.set_scale(0.8);
    scene.set_camera_view(77.0, -22.0, 53.0, 34.0, [0.0; 3], 22.0);
    scene.set_background_color("#FFFFFF");
    scene.set_lighting(1.0, 0.0, 0.0, 1.0, Color::from([255; 3]).0);
    scene.set_depth_cue(true);
    Ok(scene)
}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use cosmol_viewer::{ImageRenderer, Viewer};
    cosmol_viewer_core::register_render();
    let mut scene = build_scene(
        include_str!("../../docs-web/data/showcase/1iep-receptor.pdb"),
        include_str!("../../docs-web/data/showcase/imatinib-poses.sdf"),
    )?;
    // Keep the full ligand in frame in the narrower 4:3 export and window.
    scene.set_camera_fov(27.3);
    ImageRenderer::save_png(&scene, "flat_binding_site.png", 1200, 900)?;
    Viewer::show(&scene, 800.0, 600.0)?.keep_alive()?;
    Ok(())
}
