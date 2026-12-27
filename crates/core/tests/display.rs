use cosmol_viewer_core::{
    display::DisplayError,
    scene::Scene,
    selection::select,
    styles::{
        BallAndStick, BondPolicy, Cartoon, Coordinates, MoleculeColors, Sphere, Stick, Surface,
    },
    utils::{Interpolatable, RustLogger, Shape},
};
use cosmolkit as ck;

fn molecule(smiles: &str, xyz: Vec<[f64; 3]>) -> ck::Molecule {
    let source = ck::Molecule::from_smiles(smiles).unwrap();
    ck::Molecule::from_parts(
        source.topology().clone(),
        ck::CoordinateBlock {
            conformers_3d: vec![ck::Conformer3D::new(7, xyz, true)],
            ..Default::default()
        },
        source.properties().clone(),
    )
    .unwrap()
}

fn carbon_oxygen() -> ck::Molecule {
    molecule("CO", vec![[1.0, 2.0, 3.0], [2.2, 2.0, 3.0]])
}

#[test]
fn molecular_colors_preserve_style_type_and_commute_with_other_options() {
    use cosmol_viewer_core::styles::Representation;
    let mol = molecule("C=O", vec![[1., 2., 3.], [2.2, 2., 3.]]);
    let colors = MoleculeColors::new([("C", [0, 255, 255].into())])
        .unwrap()
        .with_atom_colors([(1, [0, 255, 0].into())])
        .unwrap();
    macro_rules! check {
        ($style:ident $(, $method:ident($arg:expr))?) => {{
            let first: $style = $style::default().colors(&colors)
                .color("#0000FF").opacity(0.6).roughness(0.2).metallic(0.3)
                .scale(1.4).silhouettes("#141414", 2.)
                .coordinates(Coordinates::ThreeD { id: 7 }) $(.$method($arg))?;
            let middle: $style = $style::default()
                .color("#0000FF").opacity(0.6).colors(&colors)
                .roughness(0.2).metallic(0.3).scale(1.4).silhouettes("#141414", 2.)
                .coordinates(Coordinates::ThreeD { id: 7 }) $(.$method($arg))?;
            let last: $style = $style::default()
                .color("#0000FF").opacity(0.6).roughness(0.2).metallic(0.3)
                .scale(1.4).silhouettes("#141414", 2.)
                .coordinates(Coordinates::ThreeD { id: 7 }) $(.$method($arg))?
                .colors(&colors);
            let mut expected = None;
            for style in [first, middle, last] {
                // Reusable styles and serialized representations retain their palette.
                let representation: Representation = style.clone().into();
                let json = serde_json::to_value(&representation).unwrap();
                let restored: Representation = serde_json::from_value(json).unwrap();
                for style in [representation, restored] {
                    let mut scene = Scene::new();
                    scene.add((&mol, style)).unwrap();
                    let groups = scene.get_instances_grouped();
                    let glyphs = if groups.spheres.is_empty() {
                        groups.sticks.iter().map(|s| s.color).collect::<Vec<_>>()
                    } else {
                        groups.spheres.iter().map(|s| s.color).collect::<Vec<_>>()
                    };
                    assert_eq!(glyphs, [[0., 0., 1., 0.6], [0., 1., 0., 0.6]]);
                    assert!(groups.sticks.is_empty() || groups.sticks.len() == 2);
                    let actual = serde_json::to_value(&scene).unwrap();
                    if let Some(expected) = &expected { assert_eq!(&actual, expected); }
                    else { expected = Some(actual); }
                }
            }
        }};
    }
    check!(BallAndStick, show_bond_order(false));
    check!(Stick, show_bond_order(false));
    check!(Sphere);
}

#[test]
fn reusable_molecular_colors_cover_atom_glyphs_and_bond_halves() {
    let mol = carbon_oxygen();
    let mut scene = Scene::new();
    scene.set("mol", &mol).unwrap();
    let original = serde_json::to_value(&scene).unwrap();

    let palette = MoleculeColors::new([("C", [0, 255, 255].into())]).unwrap();
    scene.set_molecule_palette(&palette).unwrap();
    assert_eq!(serde_json::to_value(&scene).unwrap(), original);
    scene.set("mol", &mol).unwrap();
    let groups = scene.get_instances_grouped();
    assert_eq!(groups.spheres[0].color, [0.0, 1.0, 1.0, 1.0]);
    assert_eq!(groups.sticks[0].color, [0.0, 1.0, 1.0, 1.0]);

    let highlight = palette.with_atom_colors([(1, [0, 255, 0].into())]).unwrap();
    scene
        .set(
            "mol",
            (
                &mol,
                BallAndStick::default().color("#0000FF").colors(&highlight),
            ),
        )
        .unwrap();
    let groups = scene.get_instances_grouped();
    assert_eq!(groups.spheres[0].color, [0.0, 0.0, 1.0, 1.0]);
    assert_eq!(groups.spheres[1].color, [0.0, 1.0, 0.0, 1.0]);
    assert_eq!(groups.sticks[0].color, groups.spheres[0].color);
    assert_eq!(groups.sticks[1].color, groups.spheres[1].color);

    let before = serde_json::to_value(&scene).unwrap();
    let invalid = palette.with_atom_colors([(2, [255, 0, 0].into())]).unwrap();
    assert!(matches!(
        scene.set("mol", (&mol, Stick::default().colors(&invalid))),
        Err(DisplayError::InvalidEntity {
            kind: "atom",
            index: 2
        })
    ));
    assert!(scene.set_molecule_palette(&highlight).is_err());
    assert_eq!(serde_json::to_value(&scene).unwrap(), before);

    let default = MoleculeColors::default();
    scene
        .set("mol", (&mol, BallAndStick::default().colors(&default)))
        .unwrap();
    assert_eq!(serde_json::to_value(&scene).unwrap(), original);
    scene.set_molecule_palette(&default).unwrap();
    scene.set("mol", &mol).unwrap();
    assert_eq!(serde_json::to_value(&scene).unwrap(), original);
}

#[test]
fn filtered_ids_keep_native_source_ownership_and_projection() {
    let source = carbon_oxygen();
    let other = source.clone();
    let oxygen = select(&source).atoms().filter(|id| id.index() == 1);
    assert_eq!(oxygen.ids(), &[ck::AtomId::new(1)]);
    assert!(oxygen.belongs_to(&source));
    assert!(!oxygen.belongs_to(&other));
    let mut scene = Scene::new();
    scene.set("oxygen", (&oxygen, Sphere::default())).unwrap();
    let groups = scene.get_instances_grouped();
    assert_eq!(groups.spheres.len(), 1);
    assert_eq!(groups.spheres[0].position, [2.2, 2.0, 3.0]);
}

const PROTEIN_PDB: &str = concat!(
    "ATOM      1  N   ALA A   1      11.104  13.207   9.900  1.00 20.00           N\n",
    "ATOM      2  CA  ALA A   1      12.210  13.912  10.555  1.00 20.00           C\n",
    "ATOM      3  C   ALA A   1      13.470  13.079  10.413  1.00 20.00           C\n",
    "ATOM      4  O   ALA A   1      14.000  12.500  11.000  1.00 20.00           O\n",
    "ATOM      5  N   GLY A   2      14.000  13.200  10.500  1.00 20.00           N\n",
    "ATOM      6  CA  GLY A   2      15.200  13.900  10.200  1.00 20.00           C\n",
    "ATOM      7  C   GLY A   2      16.300  13.100  10.600  1.00 20.00           C\n",
    "ATOM      8  O   GLY A   2      17.000  12.700  11.100  1.00 20.00           O\n",
);

#[test]
fn independent_displays_use_selected_entities_and_do_not_mutate_source() {
    let source = carbon_oxygen();
    let before: Vec<_> = source.conformers_3d()[0].coordinates().to_vec();
    let mut scene = Scene::new();
    scene
        .add((&select(&source).atoms(), BallAndStick::default()))
        .unwrap();
    let first = serde_json::to_value(&scene).unwrap();
    let oxygen = select(&source).atoms().element(ck::Element::O);
    scene
        .add((&oxygen, Sphere::default().scale(1.4).color("#00FF00")))
        .unwrap();
    assert_eq!(scene.unnamed_shapes.len(), 2);
    assert_eq!(
        serde_json::to_value(&scene).unwrap()["unnamed_shapes"][0],
        first["unnamed_shapes"][0]
    );
    let groups = scene.get_instances_grouped();
    assert_eq!(groups.spheres.len(), 3);
    assert_eq!(groups.sticks.len(), 2);
    assert_eq!(groups.spheres[2].position, [2.2, 2.0, 3.0]);
    assert_eq!(groups.spheres[2].color, [0.0, 1.0, 0.0, 1.0]);
    assert!((groups.spheres[2].radius - 1.52 * 1.4).abs() < 1e-6);
    assert_eq!(source.conformers_3d()[0].coordinates(), before);
}

#[test]
fn failure_is_atomic_for_named_and_unnamed_displays() {
    let source = carbon_oxygen();
    let mut scene = Scene::new();
    scene
        .set("keep", (&select(&source).atoms(), BallAndStick::default()))
        .unwrap();
    let before = serde_json::to_value(&scene).unwrap();
    assert!(matches!(
        scene.set("keep", (&select(&source).atoms(), Cartoon::default())),
        Err(DisplayError::IncompatibleStyle { .. })
    ));
    assert!(matches!(
        scene.add((&select(&source).bonds(), Sphere::default())),
        Err(DisplayError::IncompatibleStyle { .. })
    ));
    assert_eq!(serde_json::to_value(&scene).unwrap(), before);
}

#[test]
fn empty_compatible_selections_do_not_require_coordinates() {
    let source = ck::Molecule::new();
    let mut scene = Scene::new();
    scene
        .add((&select(&source).atoms(), BallAndStick::default()))
        .unwrap();
    scene
        .add((&select(&source).bonds(), Stick::default()))
        .unwrap();
    let groups = scene.get_instances_grouped();
    assert!(groups.spheres.is_empty() && groups.sticks.is_empty());
    assert_eq!(scene.unnamed_shapes.len(), 2);
}

#[test]
fn missing_coordinates_are_an_error_not_an_implicit_chemical_operation() {
    let source = ck::Molecule::from_smiles("CCO").unwrap();
    let mut scene = Scene::new();
    assert!(matches!(
        scene.add((&select(&source).atoms(), BallAndStick::default())),
        Err(DisplayError::MissingCoordinates)
    ));
    assert!(scene.unnamed_shapes.is_empty());
    assert!(source.conformers_3d().is_empty() && source.coordinates_2d().is_none());
}

#[test]
fn coordinate_choices_use_ids_and_preserve_dimension() {
    let base = carbon_oxygen();
    let source = ck::Molecule::from_parts(
        base.topology().clone(),
        ck::CoordinateBlock {
            conformers_2d: vec![ck::Conformer2D::new(7, vec![[10.0, 20.0], [30.0, 40.0]])],
            conformers_3d: vec![
                ck::Conformer3D::new(7, vec![[1.0; 3], [2.0; 3]], true),
                ck::Conformer3D::new(42, vec![[4.0; 3], [5.0; 3]], true),
            ],
            ..Default::default()
        },
        base.properties().clone(),
    )
    .unwrap();
    let mut scene = Scene::new();
    assert!(matches!(
        scene.add((&select(&source).atoms(), BallAndStick::default())),
        Err(DisplayError::AmbiguousCoordinates(2))
    ));
    assert!(matches!(
        scene.add((
            &select(&source).atoms(),
            BallAndStick::default().coordinates(Coordinates::ThreeD { id: 1 })
        )),
        Err(DisplayError::MissingConformer(1))
    ));
    assert!(scene.unnamed_shapes.is_empty());
    scene
        .add((
            &select(&source).atoms(),
            Sphere::default().coordinates(Coordinates::ThreeD { id: 42 }),
        ))
        .unwrap();
    scene
        .add((
            &select(&source).atoms(),
            Sphere::default().coordinates(Coordinates::TwoD),
        ))
        .unwrap();
    let groups = scene.get_instances_grouped();
    assert_eq!(groups.spheres[0].position, [4.0; 3]);
    assert_eq!(groups.spheres[2].position, [10.0, 20.0, 0.0]);
}

#[test]
fn centering_and_scaling_change_visual_data_only() {
    let source = carbon_oxygen();
    let mut scene = Scene::new();
    scene
        .set(
            "ligand",
            (
                &select(&source).atoms(),
                BallAndStick::default().silhouettes("#EEEEEE", 1.0),
            ),
        )
        .unwrap();
    scene.recenter_on(&source).unwrap();
    assert_eq!(scene.scene_center, [1.6, 2.0, 3.0]);
    scene.set_scale(2.0);
    let groups = scene.get_instances_grouped();
    assert_eq!(groups.spheres[0].position, [2.0, 4.0, 6.0]);
    let Shape::Silhouetted(_, settings) = &scene.named_shapes["ligand"] else {
        panic!("the display must retain its local silhouette settings");
    };
    assert_eq!(settings.width, 1.0);
    assert_eq!(source.conformers_3d()[0].coordinates()[0], [1.0, 2.0, 3.0]);
}

#[test]
fn scientific_sources_can_be_dropped_after_show_and_transport_contains_only_geometry() {
    let mut scene = Scene::new();
    {
        let source = carbon_oxygen();
        scene
            .add((
                &select(&source).atoms(),
                BallAndStick::default().silhouettes("#141414", 2.0),
            ))
            .unwrap();
    }
    let json = serde_json::to_string(&scene).unwrap();
    for scientific_field in ["atom_types", "bond_types", "conformers_3d", "residue_type"] {
        assert!(!json.contains(scientific_field));
    }
    let decoded: Scene = serde_json::from_str(&json).unwrap();
    let bytes = postcard::to_allocvec(&scene).unwrap();
    let postcard_scene: Scene = postcard::from_bytes(&bytes).unwrap();
    assert_eq!(
        serde_json::to_value(&decoded).unwrap(),
        serde_json::to_value(&scene).unwrap()
    );
    assert_eq!(
        serde_json::to_value(&postcard_scene).unwrap(),
        serde_json::to_value(&scene).unwrap()
    );
    assert_eq!(decoded.get_instances_grouped().spheres.len(), 2);
}

#[test]
fn complementary_cartoon_selections_preserve_complete_chain_geometry() {
    let protein =
        ck::Protein::from_mmcif(include_str!("../../../cosmol_viewer/examples/6fi1.cif")).unwrap();
    let triangles = |scene: &Scene| {
        let mut result = Vec::new();
        for mesh in scene._get_meshes() {
            for triangle in mesh.indices.chunks_exact(3) {
                let mut key = Vec::new();
                for &index in triangle {
                    key.extend(mesh.vertices[index as usize].to_array().map(f32::to_bits));
                    key.extend(mesh.normals[index as usize].to_array().map(f32::to_bits));
                }
                result.push(key);
            }
        }
        result.sort();
        result
    };
    let mut complete = Scene::new();
    complete.add(&protein).unwrap();
    let expected = triangles(&complete);
    assert!(!expected.is_empty());

    // Include a single residue and alternating selections: neither may become
    // an artificial spline endpoint or disappear as a one-residue fragment.
    for ids in [vec![10], (10..25).collect(), (0..100).step_by(2).collect()] {
        let selected = select(&protein)
            .residues()
            .filter(|id| ids.contains(&id.index()));
        let other = select(&protein)
            .residues()
            .filter(|id| !ids.contains(&id.index()));
        let mut split = Scene::new();
        split
            .add((&selected, Cartoon::default().color("#FF4444")))
            .unwrap();
        split
            .add((&other, Cartoon::default().color("#AAB4C0")))
            .unwrap();
        assert!(!split._get_meshes()[0].indices.is_empty());
        assert_eq!(
            triangles(&split),
            expected,
            "selection {ids:?} changed geometry"
        );
    }
}

#[test]
fn protein_cartoon_and_atom_displays_share_one_ck_source() {
    let source = ck::Protein::from_pdb(PROTEIN_PDB).unwrap();
    let before: Vec<_> = source.atoms().map(|a| a.position()).collect();
    let mut scene = Scene::new();
    scene
        .add((
            &select(&source).residues(),
            Cartoon::default().rainbow_residues(),
        ))
        .unwrap();
    scene
        .add((
            &select(&source).atoms().element(ck::Element::O),
            Sphere::default(),
        ))
        .unwrap();
    assert_eq!(scene.unnamed_shapes.len(), 2);
    assert_eq!(scene.get_instances_grouped().spheres.len(), 2);
    let meshes = scene._get_meshes();
    assert!(!meshes[0].vertices.is_empty());
    assert!(meshes[0].vertices.iter().all(|v| v.is_finite()));
    assert_eq!(meshes[0].vertices.len(), meshes[0].normals.len());
    assert_eq!(
        source.atoms().map(|a| a.position()).collect::<Vec<_>>(),
        before
    );
}

#[test]
fn surface_errors_do_not_replace_a_previous_display() {
    let source = ck::Protein::from_pdb(PROTEIN_PDB).unwrap();
    let mut scene = Scene::new();
    scene
        .set("protein", (&select(&source).residues(), Cartoon::default()))
        .unwrap();
    let before = serde_json::to_value(&scene).unwrap();
    let mut invalid = Surface::default();
    invalid.grid_spacing = 0.0;
    assert!(matches!(
        scene.set("protein", (&select(&source).atoms(), invalid)),
        Err(DisplayError::Surface(_))
    ));
    assert_eq!(serde_json::to_value(&scene).unwrap(), before);
}

#[test]
fn protein_surface_produces_finite_render_geometry() {
    let source = ck::Protein::from_pdb(PROTEIN_PDB).unwrap();
    let mut scene = Scene::new();
    let mut style = Surface::default().color("#DCE8F2").opacity(0.9);
    style.sharp_boundaries = false;
    scene.add((&select(&source).atoms(), style)).unwrap();
    let meshes = scene._get_meshes();
    assert!(!meshes[0].vertices.is_empty());
    assert!(meshes[0].vertices.iter().all(|v| v.is_finite()));
    assert_eq!(meshes[0].vertices.len(), meshes[0].normals.len());
    assert_eq!(meshes[0].colors.as_ref().unwrap()[0].w, 0.9);
}

#[test]
fn zero_length_neighbor_bond_does_not_hide_valid_bond() {
    let source = molecule("COC", vec![[1.0, 0.0, 0.0], [0.0; 3], [0.0; 3]]);
    let mut scene = Scene::new();
    scene
        .add((&select(&source).atoms(), BallAndStick::default()))
        .unwrap();
    let groups = scene.get_instances_grouped();
    assert_eq!(groups.sticks.len(), 2);
    assert!(
        groups
            .sticks
            .iter()
            .all(|s| s.start.iter().chain(&s.end).all(|x| x.is_finite()))
    );
}

#[test]
fn stick_style_preserves_double_and_triple_order_spacing() {
    let source = molecule(
        "O=C=NC#N",
        vec![
            [0.0; 3],
            [1.2, 0.0, 0.0],
            [2.4, 0.0, 0.0],
            [3.6, 0.0, 0.0],
            [4.8, 0.0, 0.0],
        ],
    );
    let mut scene = Scene::new();
    scene
        .add((&select(&source).bonds(), Stick::default()))
        .unwrap();
    let groups = scene.get_instances_grouped();
    // two double, one single and one triple bond, each colored in two halves.
    assert_eq!(groups.sticks.len(), 16);
    assert_eq!(groups.spheres.len(), 16);
    assert!(groups.sticks.iter().any(|s| (s.radius - 0.1).abs() < 1e-6));
    assert!(
        groups
            .sticks
            .iter()
            .any(|s| (s.radius - 0.2 / 3.0).abs() < 1e-6)
    );

    let mut simplified = Scene::new();
    simplified
        .add((&source, Stick::default().show_bond_order(false)))
        .unwrap();
    let groups = simplified.get_instances_grouped();
    assert_eq!(groups.sticks.len(), 8);
    assert_eq!(groups.spheres.len(), 8);
    assert!(groups.sticks.iter().all(|s| (s.radius - 0.2).abs() < 1e-6));
}

#[test]
fn aromatic_ring_keeps_inner_lines_and_bond_selection_has_no_unselected_bonds() {
    let mut xyz: Vec<_> = (0..6)
        .map(|i| {
            let angle = i as f64 * std::f64::consts::TAU / 6.0;
            [angle.cos(), angle.sin(), 0.0]
        })
        .collect();
    xyz.push([2.0, 0.0, 0.0]);
    xyz.push([3.0, 0.0, 0.0]);
    let source = molecule("c1ccccc1CO", xyz);
    let mut scene = Scene::new();
    scene
        .add((&select(&source).bonds().aromatic(), Stick::default()))
        .unwrap();
    let groups = scene.get_instances_grouped();
    assert_eq!(groups.sticks.len(), 24);
    assert_eq!(groups.spheres.len(), 24);

    // The last ring atom touches two aromatic bonds and the substituent.
    // Only its two outer halves, two inner halves and one single half remain.
    let junction = select(&source).atoms().filter_ids(&[ck::AtomId::new(5)]);
    let mut partition = Scene::new();
    partition
        .add((
            &junction,
            Stick::default().bond_policy(BondPolicy::Partition),
        ))
        .unwrap();
    let halves = partition.get_instances_grouped();
    assert_eq!(halves.sticks.len(), 5);
    assert_eq!(halves.spheres.len(), 5);

    let mut simplified = Scene::new();
    simplified
        .add((
            &select(&source).bonds().aromatic(),
            Stick::default().show_bond_order(false),
        ))
        .unwrap();
    let groups = simplified.get_instances_grouped();
    assert_eq!(groups.sticks.len(), 12);
    assert_eq!(groups.spheres.len(), 12);

    let mut balls_and_sticks = Scene::new();
    balls_and_sticks
        .add((&source, BallAndStick::default().show_bond_order(false)))
        .unwrap();
    let groups = balls_and_sticks.get_instances_grouped();
    assert_eq!(groups.sticks.len(), 16);
    assert_eq!(groups.spheres.len(), 8);
}

#[test]
fn interpolation_operates_on_visual_geometry() {
    let a = carbon_oxygen();
    let b = molecule("CO", vec![[3.0, 2.0, 3.0], [4.2, 2.0, 3.0]]);
    let mut first = Scene::new();
    let mut second = Scene::new();
    first
        .set("mol", (&select(&a).atoms(), BallAndStick::default()))
        .unwrap();
    second
        .set("mol", (&select(&b).atoms(), BallAndStick::default()))
        .unwrap();
    let midway = first.interpolate(&second, 0.5, RustLogger);
    assert_eq!(
        midway.get_instances_grouped().spheres[0].position,
        [2.0, 2.0, 3.0]
    );
}

#[test]
fn source_properties_color_original_atom_ids_not_selection_offsets() {
    let base = molecule("CCO", vec![[0.0; 3], [1.4, 0.0, 0.0], [2.8, 0.0, 0.0]]);
    for properties in [
        base.properties()
            .clone()
            .with_sdf_data_field("DUMMY_WEIGHTS", "0.25\n0.5\n0.75"),
        base.properties()
            .clone()
            .with_sdf_data_field("DUMMY_ATOM_INDICES", "3")
            .with_sdf_data_field("DUMMY_WEIGHTS", "0.75"),
    ] {
        let source = ck::Molecule::from_parts(
            base.topology().clone(),
            ck::CoordinateBlock {
                conformers_3d: base.conformers_3d().to_vec(),
                ..Default::default()
            },
            properties,
        )
        .unwrap();
        let mut scene = Scene::new();
        scene
            .add((
                &select(&source).atoms().element(ck::Element::O),
                Sphere::default(),
            ))
            .unwrap();
        let groups = scene.get_instances_grouped();
        assert_eq!(groups.spheres.len(), 1);
        assert_eq!(groups.spheres[0].color, [0.75, 0.25, 0.0, 1.0]);
    }
}

#[test]
fn oversized_f64_coordinates_are_rejected_before_scene_mutation() {
    let source = molecule("CO", vec![[f64::MAX, 0.0, 0.0], [0.0; 3]]);
    let mut scene = Scene::new();
    assert!(matches!(
        scene.add((&select(&source).atoms(), BallAndStick::default())),
        Err(DisplayError::InvalidCoordinates)
    ));
    assert!(scene.unnamed_shapes.is_empty());
}

#[test]
fn projection_extension_validates_entity_ids() {
    use cosmol_viewer_core::display::ProjectSource;
    let source = carbon_oxygen();
    assert!(matches!(
        source.project(&[ck::AtomId::new(999)], BallAndStick::default().into()),
        Err(DisplayError::InvalidEntity { .. })
    ));
    assert!(matches!(
        source.project(&[ck::BondId::new(999)], Stick::default().into()),
        Err(DisplayError::InvalidEntity { .. })
    ));
    let protein = ck::Protein::from_pdb(PROTEIN_PDB).unwrap();
    assert!(matches!(
        protein.project(&[ck::BioAtomId::new(999)], Sphere::default().into()),
        Err(DisplayError::InvalidEntity { .. })
    ));
    assert!(matches!(
        protein.project(&[ck::BioResidueId::new(999)], Cartoon::default().into()),
        Err(DisplayError::InvalidEntity { .. })
    ));
}

#[test]
fn changing_protein_mesh_topology_keeps_discrete_animation_playback() {
    let first_source = ck::Protein::from_pdb(PROTEIN_PDB).unwrap();
    let second_source =
        ck::Protein::from_mmcif(include_str!("../../../cosmol_viewer/examples/6fi1.cif")).unwrap();
    let mut first = Scene::new();
    let mut second = Scene::new();
    first
        .set(
            "protein",
            (&select(&first_source).residues(), Cartoon::default()),
        )
        .unwrap();
    second
        .set(
            "protein",
            (&select(&second_source).residues(), Cartoon::default()),
        )
        .unwrap();
    assert_ne!(
        first._get_meshes()[0].vertices.len(),
        second._get_meshes()[0].vertices.len()
    );
    let midway = first.interpolate(&second, 0.5, RustLogger);
    assert_eq!(
        serde_json::to_value(&midway).unwrap(),
        serde_json::to_value(&first).unwrap()
    );
}

#[test]
fn recenter_on_molecule_works_without_a_display_or_trait_import() {
    let source = carbon_oxygen();
    let before = source.conformers_3d()[0].coordinates().to_vec();
    let mut scene = Scene::new();
    scene.recenter_on(&source).unwrap();
    assert_eq!(scene.scene_center, [1.6, 2.0, 3.0]);
    assert!(scene.named_shapes.is_empty() && scene.unnamed_shapes.is_empty());
    assert_eq!(source.conformers_3d()[0].coordinates(), before);
}

#[test]
fn recenter_on_protein_uses_all_atoms_without_changing_coordinates() {
    let protein = ck::Protein::from_pdb(PROTEIN_PDB).unwrap();
    let before: Vec<_> = protein.atoms().map(|atom| atom.position()).collect();
    let mut scene = Scene::new();
    scene.recenter_on(&protein).unwrap();
    for axis in 0..3 {
        let expected = before.iter().map(|p| p[axis]).sum::<f64>() / before.len() as f64;
        assert!((scene.scene_center[axis] - expected as f32).abs() < 1.0e-5);
    }
    assert!(scene.named_shapes.is_empty() && scene.unnamed_shapes.is_empty());
    assert_eq!(
        protein
            .atoms()
            .map(|atom| atom.position())
            .collect::<Vec<_>>(),
        before
    );
}

#[test]
fn recenter_on_errors_leave_the_scene_unchanged() {
    let mut scene = Scene::new();
    scene.recenter([9.0, 8.0, 7.0]);
    let before = serde_json::to_value(&scene).unwrap();
    let missing = ck::Molecule::from_smiles("CO").unwrap();
    assert!(matches!(
        scene.recenter_on(&missing),
        Err(DisplayError::MissingCoordinates)
    ));
    assert_eq!(serde_json::to_value(&scene).unwrap(), before);

    let base = carbon_oxygen();
    let ambiguous = ck::Molecule::from_parts(
        base.topology().clone(),
        ck::CoordinateBlock {
            conformers_3d: vec![
                ck::Conformer3D::new(7, vec![[1.0; 3], [2.0; 3]], true),
                ck::Conformer3D::new(42, vec![[3.0; 3], [4.0; 3]], true),
            ],
            ..Default::default()
        },
        base.properties().clone(),
    )
    .unwrap();
    assert!(matches!(
        scene.recenter_on(&ambiguous),
        Err(DisplayError::AmbiguousCoordinates(2))
    ));
    assert_eq!(serde_json::to_value(&scene).unwrap(), before);

    struct NonFiniteCenter;
    impl cosmol_viewer_core::display::CenterSource for NonFiniteCenter {
        fn center(&self) -> Result<[f32; 3], DisplayError> {
            Ok([f32::NAN; 3])
        }
    }
    assert!(matches!(
        scene.recenter_on(&NonFiniteCenter),
        Err(DisplayError::InvalidCoordinates)
    ));
    assert_eq!(serde_json::to_value(&scene).unwrap(), before);
}

#[test]
fn recenter_on_empty_molecule_uses_origin_without_generating_coordinates() {
    let empty = ck::Molecule::new();
    let mut scene = Scene::new();
    scene.recenter([9.0; 3]);
    scene.recenter_on(&empty).unwrap();
    assert_eq!(scene.scene_center, [0.0; 3]);
    assert!(empty.coordinates_2d().is_none() && empty.conformers_3d().is_empty());
}

#[test]
fn whole_objects_use_the_same_core_projection_as_explicit_selections() {
    let mol = carbon_oxygen();
    let protein = ck::Protein::from_pdb(PROTEIN_PDB).unwrap();
    let mut whole = Scene::new();
    let mut selected = Scene::new();
    whole.add((&mol, BallAndStick::default())).unwrap();
    selected
        .add((&select(&mol).atoms(), BallAndStick::default()))
        .unwrap();
    whole
        .set("protein", (&protein, Cartoon::default()))
        .unwrap();
    selected
        .set(
            "protein",
            (&select(&protein).residues(), Cartoon::default()),
        )
        .unwrap();
    whole.add((&protein, Surface::default())).unwrap();
    selected
        .add((&select(&protein).atoms(), Surface::default()))
        .unwrap();
    assert_eq!(
        serde_json::to_value(&whole).unwrap(),
        serde_json::to_value(&selected).unwrap()
    );
    let before = serde_json::to_value(&whole).unwrap();
    assert!(whole.set("protein", (&mol, Cartoon::default())).is_err());
    assert_eq!(serde_json::to_value(&whole).unwrap(), before);
}

#[test]
fn default_styles_match_explicit_styles_for_objects_and_selections() {
    fn same(
        item: impl cosmol_viewer_core::display::SceneItem,
        style: impl Into<cosmol_viewer_core::styles::Representation> + Clone,
    ) {
        let mut default = Scene::new();
        let mut explicit = Scene::new();
        default.add(&item).unwrap();
        explicit.add((&item, style)).unwrap();
        assert_eq!(
            serde_json::to_value(default).unwrap(),
            serde_json::to_value(explicit).unwrap()
        );
    }
    let mol = carbon_oxygen();
    let protein = ck::Protein::from_pdb(PROTEIN_PDB).unwrap();
    same(&mol, BallAndStick::default());
    same(
        select(&mol).atoms(),
        cosmol_viewer_core::styles::Sphere::default(),
    );
    same(
        select(&mol).bonds(),
        cosmol_viewer_core::styles::Stick::default(),
    );
    same(&protein, Cartoon::default());
    same(select(&protein).residues(), Cartoon::default());
    same(
        select(&protein).atoms(),
        cosmol_viewer_core::styles::Sphere::default(),
    );
}

#[test]
fn shapes_and_scientific_objects_share_named_content_and_atomic_validation() {
    use cosmol_viewer_core::shapes::{Sphere, Stick};
    let mut scene = Scene::new();
    scene.set("item", Sphere::new([0.0; 3], 1.0)).unwrap();
    scene.set("item", &carbon_oxygen()).unwrap();
    scene
        .set("item", Stick::new([0.0; 3], [1.0; 3], 0.2))
        .unwrap();
    let before = serde_json::to_value(&scene).unwrap();
    assert!(
        scene
            .set("item", (Sphere::new([0.0; 3], 1.0), Cartoon::default()))
            .is_err()
    );
    assert!(scene.set("item", Sphere::new([0.0; 3], -1.0)).is_err());
    assert!(scene.add(Stick::new([f32::NAN; 3], [1.0; 3], 0.2)).is_err());
    assert_eq!(serde_json::to_value(&scene).unwrap(), before);
    scene.add(Sphere::new([0.0; 3], 1.0)).unwrap();
    assert_eq!(scene.named_shapes.len(), 1);
    assert_eq!(scene.unnamed_shapes.len(), 1);
}

#[test]
fn induced_pocket_omits_hydrogen_and_neighbor_halves() {
    // H-N-CA-C | N. Select the heavy atoms of residue zero only.
    let protein = ck::Protein::from_pdb(concat!(
        "ATOM      1  H   GLY A   1      -2.470   0.000   0.000  1.00  0.00           H\n",
        "ATOM      2  N   GLY A   1      -1.460   0.000   0.000  1.00  0.00           N\n",
        "ATOM      3  CA  GLY A   1       0.000   0.000   0.000  1.00  0.00           C\n",
        "ATOM      4  C   GLY A   1       1.510   0.000   0.000  1.00  0.00           C\n",
        "ATOM      5  N   GLY A   2       2.840   0.000   0.000  1.00  0.00           N\nEND\n",
    ))
    .unwrap();
    let atoms = select(&protein).atoms();
    let pocket = atoms
        .clone()
        .residue_ids(&[ck::BioResidueId::new(0)])
        .difference(&atoms.element(ck::Element::H))
        .unwrap();
    assert_eq!(pocket.len(), 3);
    for style in [
        cosmol_viewer_core::styles::Representation::from(Stick::default().show_bond_order(false)),
        BallAndStick::default().show_bond_order(false).into(),
    ] {
        let render = |policy| {
            let mut style = style.clone();
            if let Some(policy) = policy {
                style.set_bond_policy(policy).unwrap();
            }
            let mut scene = Scene::new();
            scene.add((&pocket, style)).unwrap();
            scene.get_instances_grouped()
        };
        let default = render(None);
        let partition = render(Some(BondPolicy::Partition));
        assert_eq!(default.sticks.len(), 6);
        assert_eq!(
            serde_json::to_value(default.sticks).unwrap(),
            serde_json::to_value(partition.sticks).unwrap()
        );
        let induced = render(Some(BondPolicy::Induced));
        assert_eq!(induced.sticks.len(), 4);
        assert!(
            induced
                .sticks
                .iter()
                .all(|s| (-1.46..=1.51).contains(&s.end[0]))
        );
        assert_eq!(
            induced.spheres.len(),
            if matches!(style, cosmol_viewer_core::styles::Representation::Stick(_)) {
                4
            } else {
                3
            }
        );
    }
}

#[test]
fn molecule_partition_preserves_multiple_bond_offsets_and_explicit_bonds() {
    let mol = molecule("C=O", vec![[0., 0., 0.], [1.2, 0., 0.]]);
    let oxygen = select(&mol).atoms().element(ck::Element::O);
    let mut default = Scene::new();
    default.add((&oxygen, Stick::default())).unwrap();
    assert!(default.get_instances_grouped().sticks.is_empty());
    let mut partition = Scene::new();
    partition
        .add((&oxygen, Stick::default().bond_policy(BondPolicy::Partition)))
        .unwrap();
    let halves = partition.get_instances_grouped().sticks;
    assert_eq!(halves.len(), 2);
    for policy in [BondPolicy::Partition, BondPolicy::Induced] {
        let mut explicit = Scene::new();
        explicit
            .add((&select(&mol).bonds(), Stick::default().bond_policy(policy)))
            .unwrap();
        let full = explicit.get_instances_grouped().sticks;
        assert_eq!(full.len(), 4);
        for half in &halves {
            assert!(
                full.iter()
                    .any(|s| s.start == half.start && s.end == half.end)
            );
        }
    }
}

#[test]
fn protein_molecular_styles_partition_complete_bonds_and_preserve_coordinates() {
    let source =
        ck::Protein::from_mmcif(include_str!("../../../cosmol_viewer/examples/6fi1.cif")).unwrap();
    let before = source.atoms().map(|a| a.position()).collect::<Vec<_>>();
    let atoms = select(&source).atoms();
    let highlighted = atoms
        .clone()
        .residue_ids(&[ck::BioResidueId::new(10), ck::BioResidueId::new(11)])
        .sidechain();
    assert!(!highlighted.is_empty());
    let rest = atoms.clone().difference(&highlighted).unwrap();
    assert_eq!(rest.len() + highlighted.len(), atoms.len());
    let other = source.clone();
    assert!(atoms.clone().difference(&select(&other).atoms()).is_err());
    assert_eq!(
        atoms
            .clone()
            .filter_ids(&[ck::BioAtomId::new(1), ck::BioAtomId::new(1)])
            .len(),
        1
    );
    for style in [
        cosmol_viewer_core::styles::Representation::from(BallAndStick::default()),
        Stick::default().into(),
    ] {
        let mut full = Scene::new();
        full.add((&source, style.clone())).unwrap();
        let mut split = Scene::new();
        split.add((&highlighted, style.clone())).unwrap();
        split.add((&rest, style)).unwrap();
        let a = full.get_instances_grouped();
        let b = split.get_instances_grouped();
        assert!(!a.sticks.is_empty());
        // Compare every primitive, including its endpoints, radii and element colors.
        fn sorted<T: serde::Serialize>(v: &[T]) -> Vec<String> {
            let mut v = v
                .iter()
                .map(|x| serde_json::to_string(x).unwrap())
                .collect::<Vec<_>>();
            v.sort();
            v
        }
        assert_eq!(sorted(&a.spheres), sorted(&b.spheres));
        assert_eq!(sorted(&a.sticks), sorted(&b.sticks));
    }
    assert_eq!(
        before,
        source.atoms().map(|a| a.position()).collect::<Vec<_>>()
    );
}
