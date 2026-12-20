use cosmol_viewer::{Cartoon, Scene};
use cosmolkit::Protein;

pub fn build_scene(cif: &str) -> Result<Scene, Box<dyn std::error::Error>> {
    let prot = Protein::from_mmcif(cif)?;

    let mut scene = Scene::new();
    scene.set_scale(0.2);
    scene.set("prot", (&prot, Cartoon::default().rainbow_residues()))?;
    scene.recenter_on(&prot)?;
    scene.set_background_color("#021529");
    Ok(scene)
}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use cosmol_viewer::{ImageRenderer, RenderQuality, Viewer};
    cosmol_viewer_core::register_render();
    let scene = build_scene(include_str!("6fi1.cif"))?;
    ImageRenderer::save_png(&scene, "render_protein.png", 1200, 900)?;

    let viewer = Viewer::show_with_quality(&scene, 800.0, 600.0, RenderQuality::High)?;

    viewer.keep_alive()?;

    Ok(())
}
