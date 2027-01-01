import { Sphere, Stick, Viewer, Scene, Animation, bindingContractJson } from "cosmol-viewer-generated";
import { select, Style, Selection, Selector } from "cosmol-viewer-generated";
import type { Molecule, Protein, Element } from "@cosmol-studio/cosmolkit";
import * as cv from "cosmol-viewer-generated";
// @ts-expect-error The npm entry initializes itself and has no callable default init.
cv.default();

declare const molecule: Molecule;
declare const protein: Protein;
declare const oxygen: Element;
const selectedSource: Selector = select(molecule);
const selectedAtoms: Selection = selectedSource.atoms().element(oxygen);
const selectedIds: Uint32Array = selectedAtoms.ids();
const pocketStyle: Style = Style.stick().bondPolicy(cv.BondPolicy.Induced).showBondOrder(false);
Style.ballAndStick().bondPolicy(cv.BondPolicy.Partition);
// @ts-expect-error Only BondPolicy members are accepted.
Style.stick().bondPolicy("induced");
const scientificScene: Scene = Scene.new();
const shown: void = scientificScene.add(selectedAtoms, Style.sphere().scale(1.4));
scientificScene.set("protein", protein, Style.cartoon().rainbowResidues().silhouettes(new Uint8Array([20, 20, 20]), 2));
scientificScene.recenterOn(molecule);
scientificScene.add(molecule, Style.ballAndStick());
scientificScene.add(protein, Style.surface());
const palette = cv.MoleculeColors.new({C: new Uint8Array([114, 132, 154])});
scientificScene.setMoleculePalette(palette);
scientificScene.set("molecule", molecule, Style.stick().colors(palette.withAtomColors({0: new Uint8Array([255, 180, 84])})));
scientificScene.setMoleculePalette(cv.MoleculeColors.default());
// @ts-expect-error Atom color entries use the same RGB bytes as Style.color().
palette.withAtomColors({0: [255, 180, 84]});
// @ts-expect-error Invalid scene inputs must not collapse to any.
scientificScene.add({}, Style.cartoon());
// @ts-expect-error Foreign source types must not collapse to any.
select({});
// @ts-expect-error Element filtering accepts the real CK Element type.
selectedAtoms.element(8);
// @ts-expect-error A rendering style is a native Style handle.
scientificScene.add(selectedAtoms, {kind: "sphere"});
void [shown, selectedIds];

const scene: Scene = Scene.new();
scene.setDepthCueRelativeTo(new Float32Array([12.5, 23.8, 35.6]), -5, 15);
// @ts-expect-error Coordinates use the generated Float32Array input contract.
scene.setDepthCueRelativeTo([12.5, 23.8, 35.6], 5, 20);
scene.set("sphere", Sphere.new(new Float32Array([0, 0, 0]), 1));
scene.setBackgroundColor(new Uint8Array([255, 255, 255]));
const animation: Animation = Animation.new(0.1, -1n, true);
animation.addFrame(scene);
animation.setStaticScene(scene);
const handle: Viewer = Viewer.new("canvas-id");
const quality: cv.RenderOptions = { renderScale: 2, postAntialiasing: "smaa" };
Viewer.new("canvas-id", quality);
handle.setRenderOptions(quality);
handle.setRenderOptions({});
// @ts-expect-error Render scales are numeric.
handle.setRenderOptions({ renderScale: "2" });
// @ts-expect-error Postprocessing is a fixed choice.
Viewer.new("canvas-id", { postAntialiasing: "fxaa" });
const rendered: Promise<void> = handle.render(scene);
const playing: Promise<void> = handle.play(animation);
// @ts-expect-error Construction needs a canvas ID.
Viewer.new();
// @ts-expect-error Creation and rendering are separate.
Viewer.open(scene, 800, 600);
// @ts-expect-error Playback is an instance operation.
Viewer.play(animation, 800, 600);
// @ts-expect-error Combined creation/rendering is not exported.
Viewer.openInto("canvas-id", scene);
// @ts-expect-error Combined creation/playback is not exported.
Viewer.playInto("canvas-id", animation);
const updated: void = handle.update(scene);
const logged: void = handle.cameraParameterLogging(true);
const fps: void = handle.showFps(true);
const cameraOverlay: void = handle.showCameraParameters(true);
// @ts-expect-error Logging was renamed; no compatibility alias is exported.
handle.setCameraParameterLogging(true);
const screenshot: Promise<Uint8Array> = handle.takeScreenshot();
// @ts-expect-error Async output must be concrete, never Promise<any>.
const invalidScreenshot: Promise<string> = handle.takeScreenshot();
// @ts-expect-error RGB byte vectors are distinct from coordinate vectors.
scene.setBackgroundColor(new Float32Array([1, 0, 0]));
// @ts-expect-error Loop counts retain their bigint representation.
animation.setLoops(2);
const contract: string = bindingContractJson();
// Internal notebook paths remain separate from the public typed API.
const notebook: Promise<Viewer> = Viewer.openNotebook("canvas-id", "scene-payload");
const submitted: void = handle.dispatch("command-payload");
// @ts-expect-error Notebook return-value endpoints are not supported.
handle.takeScreenshotNotebook();
// @ts-expect-error Native lifecycle methods must not appear in browser declarations.
handle.keepAlive();
// @ts-expect-error Normal JS render does not accept notebook transport payloads.
handle.render("compressed-scene");
// @ts-expect-error Normal JS update takes a Scene, not a transport payload.
handle.update("compressed-scene");
// @ts-expect-error Animation frames must be typed scenes.
animation.addFrame("compressed-scene");
void [rendered, playing, updated, logged, fps, cameraOverlay, screenshot, contract, notebook, submitted];

scientificScene.add(molecule);
scientificScene.set("protein", protein);
scientificScene.add(selectedAtoms);
scientificScene.add(Sphere.new(new Float32Array([0,0,0]), 1));
scientificScene.set("stick", Stick.new(new Float32Array([0,0,0]), new Float32Array([1,0,0]), 0.2));

const proteinAtoms = select(protein).atoms();
const sidechain = proteinAtoms.residueIds([10, 11]).sidechain();
scientificScene.set("protein", protein, Style.ballAndStick());
scientificScene.set("rest", proteinAtoms.difference(sidechain), Style.stick());
scientificScene.set("highlight", sidechain.filterIds([1, 2]), Style.stick().color(new Uint8Array([255, 68, 68])));
// @ts-expect-error Residue IDs are numeric, not PDB labels.
proteinAtoms.residueIds(["A:10"]);
