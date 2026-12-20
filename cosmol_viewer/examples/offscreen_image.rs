use cosmol_viewer::{BallAndStick, ImageRenderer, Scene};
use cosmolkit::Molecule;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mol = Molecule::from_sdf(include_str!("6fi1_ligand.sdf"))?;

    let mut scene = Scene::new();
    scene.set(
        "mol",
        (&mol, BallAndStick::default().silhouettes("#050505", 4.0)),
    )?;
    scene.recenter_on(&mol)?;

    let output = "offscreen_1200x900.png";
    ImageRenderer::save_png(&scene, output, 1200, 900)?;

    println!("saved {output}");
    Ok(())
}
