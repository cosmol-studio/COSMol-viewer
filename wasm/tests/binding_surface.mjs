import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
import test from "node:test";

const pkg = process.env.COSMOL_VIEWER_WASM_PKG;
assert.ok(pkg, "COSMOL_VIEWER_WASM_PKG must point at the generated package");
// Node consumes local bytes through the raw generated module. The default
// browser npm entry and automatic CK initialization are tested in Chromium.
const binding = await import(pathToFileURL(join(pkg, "cosmol_viewer_wasm.js")));
binding.initSync({ module: readFileSync(join(pkg, "cosmol_viewer_wasm_bg.wasm")) });
const ckTypes = await import(pathToFileURL(join(pkg, "node_modules/@cosmol-studio/cosmolkit/cosmolkit_wasm.js")));
ckTypes.initSync({ module: readFileSync(join(pkg, "node_modules/@cosmol-studio/cosmolkit/cosmolkit_wasm_bg.wasm")) });
binding.__setCkTypes(ckTypes.Molecule, ckTypes.Protein, ckTypes.Element);
binding.__setViewerTypes(binding.Selection, binding.Sphere, binding.Stick, binding.Style);

test("bond policy controls atom selection boundaries without changing the base style", () => {
    const owned = [];
    const keep = value => { owned.push(value); return value; };
    try {
        const base = keep(ckTypes.Molecule.fromSmiles("CO"));
        const mol = keep(base.withAdded3dConformer([[0, 0, 0], [1.4, 0, 0]]));
        const atoms = keep(keep(binding.select(mol)).atoms());
        const carbon = keep(atoms.filterIds([0]));
        const scene = keep(binding.Scene.new());
        const count = style => {
            scene.set("carbon", carbon, style);
            return JSON.parse(scene.toJson()).named_shapes.carbon.Display.instances.sticks.length;
        };
        for (const style of [keep(binding.Style.stick()), keep(binding.Style.ballAndStick())]) {
            const partition = keep(style.bondPolicy(binding.BondPolicy.Partition));
            assert.equal(count(partition), 1);
            assert.equal(count(keep(partition.bondPolicy(binding.BondPolicy.Induced))), 0);
            assert.equal(count(style), 0);
            for (const bad of [undefined, null, false, "0", -1, 0.5, 2, NaN]) {
                assert.throws(() => style.bondPolicy(bad), TypeError);
            }
        }
        const sphere = keep(binding.Style.sphere());
        assert.throws(() => sphere.bondPolicy(binding.BondPolicy.Induced), RangeError);
    } finally {
        for (const value of owned.reverse()) value.free();
    }
});

test("reusable molecular colors share the same atom IDs across displays and can be reset", () => {
    const rgb = (...values) => new Uint8Array(values);
    const palette = binding.MoleculeColors.new({C: rgb(0, 255, 255)});
    const highlight = palette.withAtomColors({1: rgb(0, 255, 0)});
    const defaults = binding.MoleculeColors.default();
    const scene = binding.Scene.new();
    const ballAndStick = binding.Style.ballAndStick();
    const colored = ballAndStick.colors(highlight);
    const mol = ckTypes.Molecule.fromSmiles("CO").withAdded3dConformer([[0, 0, 0], [2, 0, 0]]);
    const other = mol.copy();
    const named = name => JSON.parse(scene.toJson()).named_shapes[name].Display.instances;
    try {
        scene.setMoleculePalette(palette);
        scene.set("default", mol);
        scene.set("first", mol, colored);
        scene.set("second", other, colored);
        assert.deepEqual(named("default").sticks.map(stick => stick.color), [[0, 1, 1, 1], [1, 0, 0, 1]]);
        assert.deepEqual(named("first").sticks.map(stick => stick.color), [[0, 1, 1, 1], [0, 1, 0, 1]]);
        assert.deepEqual(named("first"), named("second"));
        assert.throws(() => binding.MoleculeColors.new({C: [255, 0, 0]}), TypeError);
        assert.throws(() => palette.withAtomColors({"-1": rgb(0, 0, 0)}), RangeError);
        assert.throws(() => scene.setMoleculePalette(highlight), /element colors only/);
        scene.setMoleculePalette(defaults);
        scene.set("default", mol);
        assert.deepEqual(named("default").sticks[0].color, [0.75, 0.75, 0.75, 1]);
        assert.deepEqual(named("first").sticks[0].color, [0, 1, 1, 1]);
    } finally {
        for (const value of [scene, colored, ballAndStick, defaults, highlight, palette, other, mol]) value.free();
    }
});

test("molecular colors commute with the other style builders", () => {
    const owned = [];
    const keep = value => { owned.push(value); return value; };
    try {
        const colors = keep(binding.MoleculeColors.new({C: new Uint8Array([114, 132, 154])}));
        const highlight = keep(colors.withAtomColors({1: new Uint8Array([0, 255, 0])}));
        const base = keep(ckTypes.Molecule.fromSmiles("C=O"));
        const mol = keep(base.withAdded3dConformer([[0, 0, 1], [2, 0, 3]]));
        for (const make of [binding.Style.ballAndStick, binding.Style.stick, binding.Style.sphere]) {
            let expected;
            for (const position of [0, 1, 2]) {
                let style = keep(make());
                if (position === 0) style = keep(style.colors(highlight));
                style = keep(keep(style.color(new Uint8Array([0, 0, 255]))).opacity(0.6));
                if (position === 1) style = keep(style.colors(highlight));
                style = keep(keep(keep(style.roughness(0.2)).metallic(0.3)).scale(1.4));
                style = keep(style.silhouettes(new Uint8Array([20, 20, 20]), 2));
                if (make !== binding.Style.sphere) style = keep(style.showBondOrder(false));
                if (position === 2) style = keep(style.colors(highlight));
                const scene = keep(binding.Scene.new());
                scene.add(mol, style);
                const actual = JSON.parse(scene.toJson());
                if (expected === undefined) expected = actual;
                else assert.deepEqual(actual, expected);
            }
        }
    } finally {
        for (const value of owned.reverse()) value.free();
    }
});

test("CK selections project molecules and proteins without viewer chemistry wrappers", async () => {
    const ckPath = join(pkg, "node_modules/@cosmol-studio/cosmolkit");
    const ck = await import(pathToFileURL(join(ckPath, "cosmolkit_wasm.js")));
    ck.initSync({module: readFileSync(join(ckPath, "cosmolkit_wasm_bg.wasm"))});
    const source = ck.Molecule.fromSmiles("CO").withAdded3dConformer([[0, 0, 1], [2, 0, 3]]);
    const selector = binding.select(source);
    const atoms = selector.atoms();
    const oxygenElement = ck.Element.fromSymbol("O");
    const oxygen = atoms.element(oxygenElement);
    assert.deepEqual(Array.from(atoms.ids()), [0, 1]);
    assert.deepEqual(Array.from(oxygen.ids()), [1]);
    const scene = binding.Scene.new();
    const balls = binding.Style.ballAndStick();
    const spheres = binding.Style.sphere();
    const scaled = spheres.scale(1.4);
    scene.set("mol", atoms, balls);
    const saved = scene.toJson();
    scene.add(oxygen, scaled);
    scene.recenterOn(source);
    assert.equal(scene.shapeCount(), 2);
    assert.deepEqual(JSON.parse(scene.toJson()).scene_center, [1, 0, 2]);
    const before = scene.toJson();
    assert.throws(() => scene.set("mol", atoms, binding.Style.cartoon()), /support/);
    assert.equal(scene.toJson(), before);
    source.setAtomPosition_(0, [9, 9, 9]);
    const fresh = binding.select(source).atoms();
    scene.set("mol", fresh, balls);
    assert.equal(scene.toJson(), before);
    const other = source.copy();
    scene.set("mol", other, balls);
    assert.notEqual(scene.toJson(), saved);
    const unpositioned = ck.Molecule.fromSmiles("CO");
    const unpositionedAtoms = binding.select(unpositioned).atoms();
    assert.throws(() => scene.add(unpositionedAtoms, balls), /no stored coordinates/);
    assert.equal(unpositioned.coordinates2d, undefined);
    assert.throws(() => binding.select({}), TypeError);
    assert.throws(() => atoms.element({atomicNumber: 8}), TypeError);
    assert.throws(() => selector.residues(), /residues/);
    assert.throws(() => spheres.scale(0), RangeError);
    assert.throws(() => spheres.opacity(NaN), RangeError);
    assert.throws(() => spheres.scale("1.4"), TypeError);
    assert.equal(binding.Molecule, undefined);
    assert.equal(binding.Protein, undefined);

    const root = new URL("../../cosmol_viewer/examples/", import.meta.url);
    const protein = ck.Protein.fromMmcif(readFileSync(new URL("6fi1.cif", root), "utf8"));
    const residues = binding.select(protein).residues();
    const cartoon = binding.Style.cartoon();
    const rainbow = cartoon.rainbowResidues();
    scene.set("protein", residues, rainbow);
    const proteinOxygens = binding.select(protein).atoms().element(oxygenElement);
    scene.add(proteinOxygens, spheres);
    const proteinBefore = scene.toJson();
    protein.translate_([1, 0, 0]);
    scene.set("protein", residues, rainbow);
    assert.equal(scene.toJson(), proteinBefore);
    for (const handle of [proteinOxygens, rainbow, cartoon, residues, protein,
        unpositionedAtoms, unpositioned, fresh, other, scaled, spheres, balls, scene,
        oxygen, oxygenElement, atoms, selector, source]) handle.free();
});


test("add, set, select and cloned scenes share one CK transfer per source", async () => {
    const ckPath = join(pkg, "node_modules/@cosmol-studio/cosmolkit");
    const ck = await import(pathToFileURL(join(ckPath, "cosmolkit_wasm.js")));
    const protein = ck.Protein.fromMmcif(readFileSync(new URL("../../cosmol_viewer/examples/6fi1.cif", import.meta.url), "utf8"));
    const mol = ck.Molecule.fromSmiles("CO").withAdded3dConformer([[0, 0, 0], [2, 0, 0]]);
    let proteinTransfers = 0, moleculeTransfers = 0;
    const proteinTransfer = protein.toTransferBinary.bind(protein);
    const moleculeTransfer = mol.toTransferBinary.bind(mol);
    protein.toTransferBinary = () => { proteinTransfers++; return proteinTransfer(); };
    mol.toTransferBinary = () => { moleculeTransfers++; return moleculeTransfer(); };
    const scene = binding.Scene.new();
    const cartoon = binding.Style.cartoon();
    const surface = binding.Style.surface();
    const balls = binding.Style.ballAndStick();
    scene.add(protein);
    scene.add(protein, surface);
    scene.set("ligand", mol);
    const proteinSelector = binding.select(protein);
    const residues = proteinSelector.residues();
    const moleculeSelector = binding.select(mol);
    const atoms = moleculeSelector.atoms();
    scene.set("protein", residues, cartoon);
    scene.set("ligand", atoms, balls);
    // Passing a selection must not consume it.
    scene.add(residues, cartoon);
    assert.ok(residues.len() > 0);
    const clone = scene.cloneScene();
    scene.free();
    clone.add(protein, cartoon);
    clone.add(mol, balls);
    clone.recenterOn(protein);
    assert.equal(proteinTransfers, 1);
    assert.equal(moleculeTransfers, 1);
    const before = clone.toJson();
    assert.throws(() => clone.set("protein", mol, cartoon), /support/);
    assert.throws(() => clone.add({}, cartoon), TypeError);
    assert.equal(clone.toJson(), before);
    for (const value of [clone, residues, atoms, proteinSelector, moleculeSelector, cartoon, surface, balls, protein, mol]) value.free();
});

test("generated browser API has the declared names and native-only restrictions", () => {
    const handle = binding.Viewer.prototype;
    assert.equal(binding.WebHandle, undefined);
    for (const name of ["update", "dispatch", "cameraParameterLogging", "showFps", "showCameraParameters", "takeScreenshot"]) {
        assert.equal(typeof handle[name], "function", name);
    }
    const rows = JSON.parse(binding.bindingContractJson());
    const wait = rows.find(row => row.semantic_id === "Viewer.keep_alive");
    assert.deepEqual(wait.python.platforms, ["native"]);
    assert.equal(wait.javascript.name, null);
    assert.ok(wait.javascript.unsupported_reason);
    assert.equal(typeof handle.keepAlive, "undefined");
    assert.equal(typeof handle.takeScreenshotNotebook, "undefined");
    const screenshot = rows.find(row => row.semantic_id === "Viewer.take_screenshot");
    assert.equal(screenshot.javascript.notebook_endpoint, null);
    for (const row of rows) {
        if (row.javascript.name) {
            const [owner, method] = row.javascript.name.split(".");
            const type = binding[owner];
            assert.ok(type, owner);
            assert.ok(method ? typeof type[method] === "function" || typeof type.prototype[method] === "function" : typeof type === "function", row.semantic_id);
        }
        if (row.javascript.notebook_endpoint) {
            const [owner, method] = row.javascript.notebook_endpoint.split(".");
            assert.ok(typeof binding[owner][method] === "function" || typeof binding[owner].prototype[method] === "function");
        }
    }
});

test("viewer construction requires an existing canvas and exposes separate render/play", async () => {
    assert.throws(() => binding.Viewer.new("missing-canvas"), /Canvas not found/);
    assert.equal(binding.Viewer.open, undefined);
    assert.equal(binding.Viewer.play, undefined);
    assert.equal(binding.Viewer.openInto, undefined);
    assert.equal(binding.Viewer.playInto, undefined);
    assert.equal(typeof binding.Viewer.prototype.render, "function");
    assert.equal(typeof binding.Viewer.prototype.play, "function");
    await assert.rejects(binding.Viewer.openNotebook("missing-canvas", "invalid"), /decode failed/);
    await assert.rejects(binding.Viewer.playNotebook("missing-canvas", "CMV99:R:AAAA"), /unsupported payload version/);
    await assert.rejects(binding.Viewer.openNotebook("missing-canvas", "CMV1:AAAA"), /unsupported payload version/);
});

test("JS creates and modifies real Scene/Animation state without transport payloads", () => {
    const scene = binding.Scene.new();
    scene.set("sphere", binding.Sphere.new(new Float32Array([0, 0, 0]), 1));
    scene.set("stick", binding.Stick.new(new Float32Array([0, 0, 0]), new Float32Array([1, 0, 0]), 0.1));
    scene.setBackgroundColor(new Uint8Array([0, 0, 0]));
    scene.setTransparentBackground(true);
    scene.setAutoRotate(true, 20);
    scene.setCameraView(0, 0, 0, 35, new Float32Array([0, 0, 0]), 15);
    scene.setDepthCueRange(0.2, 0.8);
    scene.setDepthCueRelativeTo(new Float32Array([12.5, 23.8, 35.6]), -5, 15);
    const depthCue = JSON.parse(scene.toJson()).depth_cue;
    assert.deepEqual(depthCue.range.RelativeToPoint.start, -5);
    assert.deepEqual(depthCue.range.RelativeToPoint.end, 15);
    assert.equal(depthCue.enabled, false);
    assert.throws(() => scene.setDepthCueRelativeTo(new Float32Array([0, 0]), 0, 1));
    assert.throws(() => scene.setDepthCueRelativeTo(new Float32Array([NaN, 0, 0]), 0, 1));
    assert.throws(() => scene.setDepthCueRelativeTo(new Float32Array(3), 0, Infinity));
    assert.throws(() => scene.setDepthCueRelativeTo(new Float32Array(3), 5, -5));
    assert.deepEqual(JSON.parse(scene.toJson()).depth_cue, depthCue);
    scene.setDepthCueRange(0.2, 0.8);
    assert.equal(JSON.parse(scene.toJson()).depth_cue.range.SceneFraction.start, 0.2);
    assert.equal(scene.shapeCount(), 2);
    const animation = binding.Animation.new(0.1, -1n, false);
    animation.addFrame(scene);
    scene.setScale(2);
    animation.addFrame(scene);
    animation.setStaticScene(scene);
    animation.setInterval(0.2);
    animation.setLoops(2n);
    animation.setInterpolate(true);
    const state = JSON.parse(animation.toJson());
    assert.equal(state.frames[0].scale, 1);
    assert.equal(state.frames[1].scale, 2);
    assert.equal(state.static_scene.scale, 2);
    assert.equal(state.interval, 200);
    assert.equal(state.loops, 2);
    assert.equal(state.interpolate, true);
    assert.equal(animation.frameCount(), 2);
    assert.equal(scene.shapeCount(), 2);
    const copy = scene.cloneScene();
    copy.setScale(3);
    assert.equal(JSON.parse(scene.toJson()).scale, 2);
    scene.mergeShapes(scene); // Shared/self-alias inputs must not deadlock.
    assert.equal(scene.shapeCount(), 4);
    scene.removeShape("sphere");
    assert.equal(scene.shapeCount(), 3);
    assert.throws(() => scene.removeShape("missing"), /not found/);
    assert.throws(() => scene.recenter(new Float32Array([0, 0])), /three coordinates/);
    assert.throws(() => scene.setDepthCueRange(0.8, 0.2), /Depth cue range/);
    assert.throws(() => scene.setScale(-1), /positive/);
    copy.free();
    animation.free();
    scene.free();
});

test("checked JS values reject coercion and leave native state unchanged", async () => {
    const scene = binding.Scene.new();
    const animation = binding.Animation.new(0.1, -1n, false);
    const beforeScene = scene.toJson();
    const beforeAnimation = animation.toJson();
    for (const invalid of ["2", true, null, undefined, {}, [2]]) {
        assert.throws(() => scene.setScale(invalid), TypeError);
        assert.throws(() => animation.setInterval(invalid), TypeError);

    }
    for (const invalid of [2, true, null, undefined, {}, ["canvas"]]) {
        assert.throws(() => binding.Viewer.new(invalid), TypeError);
    }
    for (const invalid of [0, 1, "false", null, undefined]) {
        assert.throws(() => scene.setTransparentBackground(invalid), TypeError);
        assert.throws(() => animation.setInterpolate(invalid), TypeError);
    }
    for (const invalid of [2, "2", true, 1n << 63n, -(1n << 63n) - 1n]) {
        assert.throws(() => animation.setLoops(invalid), TypeError);
        assert.throws(() => binding.Animation.new(0.1, invalid, false), TypeError);
    }
    for (const invalid of [[255, 0, 0], new Float32Array([255, 0, 0]), "red"]) {
        assert.throws(() => scene.setBackgroundColor(invalid), TypeError);
    }
    for (const invalid of [[0, 0, 0], new Float64Array([0, 0, 0]), "0,0,0"]) {
        assert.throws(() => scene.recenter(invalid), TypeError);
    }
    assert.throws(() => scene.set(12, binding.Sphere.new(new Float32Array([0, 0, 0]), 1)), TypeError);
    assert.throws(() => scene.setAutoRotate(true, "2"), TypeError);
    assert.throws(() => scene.recenter(new Float32Array([0, 0, 0, 1])), /three coordinates/);
    assert.equal(scene.toJson(), beforeScene);
    assert.equal(animation.toJson(), beforeAnimation);
    assert.throws(() => animation.addFrame({}), /Scene/);
    animation.free();
    scene.free();
});

test("default styles, reusable shapes and named replacement share add/set", async () => {
    const ck = await import(pathToFileURL(join(pkg, "node_modules/@cosmol-studio/cosmolkit/cosmolkit_wasm.js")));
    const mol = ck.Molecule.fromSmiles("CO").withAdded3dConformer([[0,0,0], [1,0,0]]);
    const scene = binding.Scene.new(), explicit = binding.Scene.new();
    const style = binding.Style.ballAndStick();
    scene.set("item", mol);
    explicit.set("item", mol, style);
    assert.equal(scene.toJson(), explicit.toJson());
    const whole = scene.toJson();
    const selector = binding.select(mol), atoms = selector.atoms();
    const atomStyle = binding.Style.sphere();
    scene.set("item", atoms);
    explicit.set("item", atoms, atomStyle);
    assert.equal(scene.toJson(), explicit.toJson());
    assert.notEqual(scene.toJson(), whole);
    for (const value of [atoms, selector, atomStyle]) value.free();
    const sphere = binding.Sphere.new(new Float32Array([0,0,0]), 1);
    const stick = binding.Stick.new(new Float32Array([0,0,0]), new Float32Array([1,0,0]), 0.2);
    scene.set("item", sphere);
    const before = scene.toJson();
    assert.throws(() => scene.set("item", sphere, style), /already carry/);
    assert.equal(scene.toJson(), before);
    scene.set("item", stick);
    scene.add(sphere);
    scene.add(sphere, undefined);
    scene.add(stick, null);
    assert.equal(scene.shapeCount(), 4);
    assert.throws(() => binding.Sphere.new(new Float32Array([0,0]), 1));
    assert.throws(() => binding.Stick.new(new Float32Array([0,0,0]), new Float32Array([1,0,0]), -1));
    for (const name of ["addSphere", "addStick"]) assert.equal(scene[name], undefined);
    for (const value of [scene, explicit, sphere, stick, style, mol]) value.free();
});


test("replacement releases unused imports while selections, clones and merged content retain them", () => {
    const mol = ckTypes.Molecule.fromSmiles("CO").withAdded3dConformer([[0,0,0],[1,0,0]]);
    let imports = 0;
    const transfer = mol.toTransferBinary.bind(mol);
    mol.toTransferBinary = () => { imports++; return transfer(); };
    const probe = () => { const selector = binding.select(mol); selector.free(); };
    const scene = binding.Scene.new();
    const sphere = binding.Sphere.new(new Float32Array([0,0,0]), 1);
    scene.set("a", mol);
    scene.set("b", mol);
    scene.recenterOn(mol);
    const cartoon = binding.Style.cartoon();
    assert.throws(() => scene.set("a", mol, cartoon), /support/);
    probe(); assert.equal(imports, 1);
    const clone = scene.cloneScene();
    const merged = binding.Scene.new();
    merged.mergeShapes(scene);
    scene.set("a", sphere);
    scene.removeShape("b");
    probe(); assert.equal(imports, 1);
    clone.free();
    probe(); assert.equal(imports, 1);
    merged.free();
    probe(); assert.equal(imports, 2);
    scene.set("a", mol);
    const selector = binding.select(mol), atoms = selector.atoms();
    selector.free();
    scene.set("a", sphere);
    probe(); assert.equal(imports, 3);
    atoms.free();
    probe(); assert.equal(imports, 4);
    scene.add(mol);
    scene.set("a", mol);
    scene.removeShape("a");
    probe(); assert.equal(imports, 5);
    scene.free();
    probe(); assert.equal(imports, 6);
    for (const value of [sphere, cartoon, mol]) value.free();
});


test("protein molecular styles and sidechain selections share the CK source", () => {
    const protein = ckTypes.Protein.fromMmcif(readFileSync(new URL("../../cosmol_viewer/examples/6fi1.cif", import.meta.url), "utf8"));
    const original = protein.toTransferBinary.bind(protein);
    let transfers = 0;
    protein.toTransferBinary = () => { transfers++; return original(); };
    const selector = binding.select(protein);
    const atoms = selector.atoms();
    const residues = selector.residues();
    const subset = atoms.residueIds([10, 11]);
    const highlight = subset.sidechain();
    const rest = atoms.difference(highlight);
    const ids = atoms.filterIds([1, 1]);
    assert.deepEqual(Array.from(ids.ids()), [1]);
    assert.ok(highlight.len() > 0);
    assert.equal(rest.len() + highlight.len(), atoms.len());
    const scene = binding.Scene.new();
    const balls = binding.Style.ballAndStick();
    const sticks = binding.Style.stick();
    scene.add(protein, balls);
    const full = JSON.parse(scene.toJson());
    scene.set("rest", rest, sticks);
    scene.set("highlight", highlight, sticks);
    assert.equal(scene.shapeCount(), 3);
    assert.equal(transfers, 1);
    assert.ok(JSON.stringify(full).includes('sticks'));
    const other = protein.copy();
    const otherSelector = binding.select(other);
    const otherAtoms = otherSelector.atoms();
    assert.throws(() => atoms.difference(otherAtoms), /different source/);
    assert.throws(() => atoms.difference(residues), /same kind/);
    assert.throws(() => residues.sidechain(), /protein atom/);
    assert.throws(() => atoms.residueIds([-1]));
    for (const handle of [scene, balls, sticks, ids, rest, highlight, subset, atoms, residues, selector, otherAtoms, otherSelector, other, protein]) handle.free();
});
