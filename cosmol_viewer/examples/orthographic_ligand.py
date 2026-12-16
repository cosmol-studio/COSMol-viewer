"""Render the second-ranked 6E3M pose with three torsion axes highlighted."""

from pathlib import Path

from cosmolkit import Molecule
from cosmol_viewer import Antialiasing, ImageOptions, MoleculeColors, Scene, StickStyle, select

examples = Path(__file__).resolve().parent
ligand = Molecule.from_sdf((examples / "6e3m_pose2.sdf").read_text(encoding="utf-8"))
bonds = select(ligand).bonds()
axes = bonds.filter_ids([
    ligand.bond_between_atoms(i, j) for i, j in [(1, 3), (8, 9), (12, 13)]
])

scene = Scene()
# The vertical span controls framing independently of camera distance and FOV.
scene.set_camera_view(distance=15, orthographic=True, ortho_height=13.45)
scene.set_transparent_background(True)
scene.set_depth_cue(False)
scene.set_lighting(ambient=0.72, diffuse=0.44, specular=0.1, color="#FFFFFF")
# Keep just the outer contour of this nearly planar ligand.
scene.set_silhouettes(color="#34404D", width=3, depth_jump=1.0)

colors = MoleculeColors(elements={"C": "#FF8900", "N": "#3D63C7", "O": "#ED2423"})
sticks = StickStyle().show_bond_order(False).scale(1.15).roughness(0.66)
scene.set("ligand", bonds.difference(axes), sticks.colors(colors))
scene.set("torsions", axes, sticks.color("#7955AF"))

output = examples.parent / "orthographic_ligand.png"
options = ImageOptions(width=1280, height=1280, antialiasing=Antialiasing.supersampling(2))
scene.save_image(output, options=options)
print(f"Saved {output}")
