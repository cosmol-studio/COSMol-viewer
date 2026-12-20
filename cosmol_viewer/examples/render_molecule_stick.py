from pathlib import Path

import cosmolkit as ck
from cosmol_viewer import StickStyle, Scene, Viewer

mol_data = Path(__file__).with_name("6fi1_ligand.sdf").read_text(encoding="utf-8")

mol = ck.Molecule.from_sdf(mol_data)

scene = Scene()
scene.set_scale(1.2)

scene.set("molecule", mol, StickStyle().silhouettes("#EEEEEE", 4))
scene.recenter_on(mol)
scene.set_camera_view(azimuth=-65, elevation=15, roll=-25, distance=32, fov=18)

scene.save_image("render_molecule_stick.png", width=1200, height=900)

viewer = Viewer.show(scene, width=800, height=600)

viewer.keep_alive()
