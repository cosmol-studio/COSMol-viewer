pub struct Entry {
    pub id: &'static str,
    pub title: &'static str,
    pub detail: &'static str,
}

pub const ENTRIES: &[Entry] = &[
    Entry {
        id: "flat_binding_site",
        title: "Inside the binding site",
        detail: "1IEP · Imatinib in a blue ribbon pocket, with flat lighting and depth cueing.",
    },
    Entry {
        id: "render_protein",
        title: "Rainbow backbone",
        detail: "6FI1 · Follow the protein sequence along a continuous cartoon ribbon.",
    },
    Entry {
        id: "flat_lighting",
        title: "Flat element colors",
        detail: "6FI1 · Gold carbon atoms and dark outlines under uniform ambient light.",
    },
    Entry {
        id: "protein_representation_panels",
        title: "Protein representations",
        detail: "1DB1 · Compare four views of the same 23 residues in blue.",
    },
    Entry {
        id: "protein_ligand",
        title: "Ligand close-up",
        detail: "6FI1 · A ball-and-stick ligand framed by the surrounding protein.",
    },
    Entry {
        id: "render_molecule_stick",
        title: "Bond geometry",
        detail: "6FI1 · A stick representation with element colors and visible bond orders.",
    },
    Entry {
        id: "protein_sticks",
        title: "Side chains",
        detail: "6FI1 · Locate selected side chains in an all-stick protein view.",
    },
    Entry {
        id: "render_molecule",
        title: "Ball and stick",
        detail: "6FI1 · Inspect atom positions and connectivity on a rotating ligand.",
    },
    Entry {
        id: "animation_dynamic_update",
        title: "Dynamic geometry",
        detail: "Six spheres change position, size and color as the scene updates.",
    },
];
