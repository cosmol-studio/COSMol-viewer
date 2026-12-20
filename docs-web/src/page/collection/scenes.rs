use cosmol_viewer::Scene;

// Share the scene builders with the linked native examples.
#[path = "../../../../cosmol_viewer/examples/animation_dynamic_update.rs"]
pub mod animation_dynamic_update;
#[path = "../../../../cosmol_viewer/examples/flat_binding_site.rs"]
mod flat_binding_site;
#[path = "../../../../cosmol_viewer/examples/flat_lighting.rs"]
mod flat_lighting;
#[path = "../../../../cosmol_viewer/examples/protein_ligand.rs"]
mod protein_ligand;
#[path = "../../../../cosmol_viewer/examples/protein_representation_panels.rs"]
mod protein_representation_panels;
#[path = "../../../../cosmol_viewer/examples/protein_sticks.rs"]
mod protein_sticks;
#[path = "../../../../cosmol_viewer/examples/render_molecule.rs"]
mod render_molecule;
#[path = "../../../../cosmol_viewer/examples/render_molecule_stick.rs"]
mod render_molecule_stick;
#[path = "../../../../cosmol_viewer/examples/render_protein.rs"]
mod render_protein;

pub async fn build(
    id: &str,
    data: impl AsyncFn(&'static str) -> Result<String, String>,
) -> Result<Vec<Scene>, String> {
    if id == "protein_representation_panels" {
        return protein_representation_panels::build_panels(include_str!(
            "../../../data/showcase/1db1-receptor.pdb"
        ))
        // The first view is also the offscreen gallery thumbnail. Keep the
        // original four-panel export order in the standalone example.
        .map(|[alternate_ca, all_ca, sticks, cartoon]| vec![sticks, alternate_ca, all_ca, cartoon])
        .map_err(|e| e.to_string());
    }
    match id {
        "flat_binding_site" => flat_binding_site::build_scene(
            include_str!("../../../data/showcase/1iep-receptor.pdb"),
            include_str!("../../../data/showcase/imatinib-poses.sdf"),
        ),
        "render_protein" => render_protein::build_scene(&data("6fi1.cif").await?),
        "protein_ligand" => {
            protein_ligand::build_scene(&data("6fi1.cif").await?, &data("6fi1_ligand.sdf").await?)
        }
        "protein_sticks" => protein_sticks::build_scene(&data("6fi1.cif").await?),
        "render_molecule" => render_molecule::build_scene(&data("6fi1_ligand.sdf").await?),
        "render_molecule_stick" => {
            render_molecule_stick::build_scene(&data("6fi1_ligand.sdf").await?)
        }
        "flat_lighting" => flat_lighting::build_scene(&data("6fi1_ligand.sdf").await?),
        "animation_dynamic_update" => animation_dynamic_update::frame(0.),
        _ => return Err(format!("Unknown example: {id}")),
    }
    .map(|scene| vec![scene])
    .map_err(|e| e.to_string())
}
