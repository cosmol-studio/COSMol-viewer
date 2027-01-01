JavaScript Workflows
====================

.. meta::
   :description: Compose molecular and protein scenes, reuse imported sources, select subsets, update shapes, animate scenes and capture browser images with COSMol Viewer.

Protein and molecular styles
----------------------------

.. code-block:: javascript

   const protein = ck.Protein.fromMmcif(cifText);
   const scene = cv.Scene.new();
   scene.set("protein", protein); // default Cartoon
   const surface = cv.Style.surface().opacity(0.5);
   scene.add(protein, surface);
   scene.recenterOn(protein);

The same live CK object is imported once. ``add``, ``set``, ``select`` and
``recenterOn`` reuse the native snapshot. If scientific data changes while that
snapshot is retained, pass a new CK object to import the edited value. Styles and
camera operations do not mutate the scientific source.

Replacing or removing named content releases the old imported source once no
other content in that scene uses it. Selections, cloned scenes and merged content
retain their own references. Failed replacements preserve the old content and
ownership. ``recenterOn`` stores only the center. After all owners release an
import, passing the CK object again imports its current data.

Depth cueing
------------

.. code-block:: javascript

   const center = new Float32Array([12.5, 23.8, 35.6]);
   scene.recenter(center);
   scene.setDepthCue(true);
   scene.setDepthCueRelativeTo(center, 5, 20);

This fades geometry by camera-axis distance behind a fixed original-coordinate
point, independently of scene bounds. Offsets use input coordinate units
(typically angstroms), and scene scale is applied automatically. Negative
offsets are in front of the point. For example, ``-5, 15`` starts fading 5 units
in front and reaches the cue color 15 units behind it.

The point does not automatically follow moving objects. Calling
``setDepthCueRange(0.5, 1)`` restores scene-fraction mode. Range setters do not
enable depth cueing. Coordinates and offsets must be finite, ``start < end``;
scene scale must be finite and positive. Geometry opacity and silhouette colors
are unaffected. Depth cueing remains disabled by default.

Molecular colors
----------------

.. include:: ../shared/molecular_colors.inc

The code below uses three positioned CK molecules, ``molecule``, ``first``,
and ``second``. The last two share atom IDs for reuse of one highlight
scheme. JavaScript accepts RGB colors as ``Uint8Array`` values.

.. code-block:: javascript

   const coloredScene = cv.Scene.new();
   const palette = cv.MoleculeColors.new({C: new Uint8Array([92, 203, 229])});
   coloredScene.setMoleculePalette(palette);
   const sticks = cv.Style.stick();
   coloredScene.set("reference", molecule, sticks);

   const shared = palette.withAtomColors({0: new Uint8Array([255, 209, 102])});
   const highlighted = sticks.colors(shared);
   coloredScene.set("first", first, highlighted);
   coloredScene.set("second", second, highlighted);

   // Give only the second display a different atom color.
   const pink = palette.withAtomColors({0: new Uint8Array([242, 131, 203])});
   const pinkSticks = sticks.colors(pink);
   coloredScene.set("second", second, pinkSticks);

   const defaults = cv.MoleculeColors.default();
   const builtinSticks = sticks.colors(defaults);
   coloredScene.set("second", second, builtinSticks);
   coloredScene.setMoleculePalette(defaults);
   for (const value of [builtinSticks, defaults, pinkSticks, pink, highlighted, shared, sticks, palette]) {
       value.free();
   }

Run the `browser example <https://github.com/cosmol-studio/COSMol-viewer/tree/main/wasm/examples/browser>`_
and select **Molecular colors**. Top left uses the scene palette, top right and
bottom left share yellow highlights, and bottom right uses a separate pink
scheme. Use **Restore built-in colors** to compare with the original appearance.

Selections
----------

.. code-block:: javascript

   const selector = cv.select(protein);
   const atoms = selector.atoms();
   const oxygen = ck.Element.fromSymbol("O");
   const selected = atoms.element(oxygen);
   const highlight = cv.Style.sphere().scale(1.4);
   scene.set("oxygen", selected, highlight);

Selections already retain their source; never pass it again. Atom selections
default to Sphere regardless of their source, bond selections to Stick, and
residue selections to Cartoon. Whole Molecule objects default to BallAndStick
and whole Protein objects to Cartoon. Molecular bond selections support ``aromatic()``.

Protein atoms and bonds
-----------------------

Proteins also accept ``Style.ballAndStick()`` and ``Style.stick()`` directly:

.. code-block:: javascript

   const molecularScene = cv.Scene.new();
   const sticks = cv.Style.stick();
   molecularScene.add(protein, sticks);
   sticks.free();

For independently colored side chains, build complementary atom selections:

.. code-block:: javascript

   const source = cv.select(protein);
   const allAtoms = source.atoms();
   const selectedResidues = allAtoms.residueIds([10, 11, 12, 13, 14]);
   const sidechains = selectedResidues.sidechain();
   const remaining = allAtoms.difference(sidechains);
   const baseStyle = cv.Style.stick();
   const red = baseStyle.color(new Uint8Array([255, 68, 68]));
   const coloredScene = cv.Scene.new();
   coloredScene.set("protein", remaining, baseStyle);
   coloredScene.set("sidechains", sidechains, red);
   coloredScene.recenterOn(protein);
   // An existing <canvas id="protein-viewer"> is required.
   const proteinViewer = cv.Viewer.new("protein-viewer");
   await proteinViewer.render(coloredScene);
   for (const value of [red, baseStyle, remaining, sidechains,
                        selectedResidues, allAtoms, source]) value.free();
   // Keep coloredScene for updates; dispose it and proteinViewer when finished.

``residueIds`` accepts zero-based CK residue IDs, not PDB sequence numbers.
``sidechain`` selects heavy atoms excluding H and backbone names N, CA, C, O,
OXT. ``filterIds([id, ...])`` intersects explicit entity IDs; ``difference``
requires the same source object and entity kind. Selections remain reusable.

By default, protein BallAndStick/Stick selections split bonds at their midpoints,
so complementary selections meet without missing connections. CK chemical graph
conversion runs in Rust once while its displays are retained, preserving atoms
and coordinates with sanitization and hydrogen removal disabled. CK proximity
bonding supplements source connectivity; Viewer adds no separate bond inference.
Whole proteins still default to Cartoon and atom selections to Sphere.

Use ``cv.BondPolicy.Induced`` to omit bonds to atoms outside a selection.
This is the default for molecule atoms. For example, to display just the
side chains without half-bonds to the backbone, use the following before
freeing the selection:

.. code-block:: javascript

   const isolated = baseStyle.bondPolicy(cv.BondPolicy.Induced);
   const pocketScene = cv.Scene.new();
   pocketScene.set("sidechains", sidechains, isolated);
   isolated.free();

``cv.BondPolicy.Partition`` draws the half adjacent to each selected atom.
Both policies preserve explicitly selected bonds in full.

Shapes and dynamic updates
--------------------------

.. code-block:: javascript

   const marker = cv.Sphere.new(new Float32Array([0, 0, 0]), 0.5);
   scene.set("marker", marker);
   const moved = cv.Sphere.new(new Float32Array([1, 0, 0]), 0.5);
   scene.set("marker", moved);
   viewer.update(scene);

Shapes carry their own material. ``color`` and ``opacity`` return styled copies;
passing an additional scientific Style to a positioned shape is an error.
Scene insertion snapshots shape values, so later handle disposal is safe.

Use scene silhouettes to draw edges where visible geometry changes depth,
including Cartoon ribbons, molecular surfaces, and positioned shapes. The
optional parameters set the line color, width in logical pixels, and depth jump
as a fraction of the scene depth. The viewer keeps the logical width fixed
during camera zoom and adjusts physical pixels to the display scale.

.. code-block:: javascript

   scene.setSilhouettes(true, new Uint8Array([80, 80, 80]), 1, 0.03);
   viewer.update(scene);

The clipping range automatically fits a padded bounding sphere so that
rotating a flat molecule does not collapse the depth threshold.

Set a display's silhouettes through its style using the same width units.
An explicit display setting takes precedence over the scene default, and a
width of zero disables the display's silhouettes.

.. code-block:: javascript

   const sticks = cv.Style.stick();
   const ligandStyle = sticks.silhouettes(new Uint8Array([20, 20, 20]), 2);
   scene.set("ligand", ligand, ligandStyle);

Orthographic camera
-------------------

Perspective is the default. Parallel projection keeps apparent size independent
of distance. Height is the vertical span in world units after scene scaling.
Omit it when switching from perspective to match the framing at the target.
The wheel changes the span while the camera stays in place.

.. code-block:: javascript

   scene.setOrthographic(true, 13.45);
   viewer.update(scene);
   scene.setOrthographic(false);
   viewer.update(scene);

Interactive quality
-------------------

The optional startup settings control scene quality independently of its content:

.. code-block:: javascript

   const viewer = cv.Viewer.new("molecule-viewer", {
       renderScale: 2,
       postAntialiasing: "smaa",
   });
   await viewer.render(scene);

   // Each call replaces the settings; omitted fields use their defaults.
   viewer.setRenderOptions({ postAntialiasing: "smaa" });
   viewer.setRenderOptions({}); // Restore the original rendering path.

``renderScale`` defaults to 1 and accepts numbers from 1 to 4, including fractional
values such as 1.5. It multiplies both physical dimensions after display scaling
(DPR), renders scene color, depth and silhouettes at that resolution, then
downsamples on the GPU. Logical silhouette widths and screenshot dimensions stay
the same. Doubling the scale uses four times as many scene pixels.

``postAntialiasing`` defaults to ``"none"``. ``"smaa"`` enables SMAA 1x with the
High preset at the final canvas resolution, smoothing geometry and silhouette
edges together. It works independently of supersampling and preserves the
existing hardware MSAA configuration. Both controls affect the scene; interface
overlays remain at their normal resolution.

Settings survive scene updates and animation playback. The original one-argument
``Viewer.new(canvasId)`` keeps its previous defaults and incurs no additional
postprocessing passes. Internal targets are limited by the GPU's texture and
renderbuffer limits and a 32-megapixel budget; large canvases need lower scales.

Multishadow
-----------

Enable ambient occlusion to darken creases, overlapping ribbons, and pockets.
Opaque geometry casts shadows from multiple directions. The direction count
defaults to 32 and accepts 8–64. Camera motion reuses the shadow maps.

.. code-block:: javascript

   scene.setMultishadow(true, 32);
   scene.setLighting(1.0, 0.0, 0.0, 1.0, new Uint8Array([255, 255, 255]));
   viewer.update(scene);

Multishadow is off by default. Use ``scene.setMultishadow(false)`` to disable it.
Fewer directions reduce GPU work when geometry changes every frame.

Animation
---------

Create a canvas for playback and bind a viewer before starting the animation:

.. code-block:: html

   <canvas id="animation-viewer" width="800" height="500"
           style="width:800px;height:500px"></canvas>

.. code-block:: javascript

   const animation = cv.Animation.new(0.05, -1n, false);
   animation.addFrame(scene);
   scene.setScale(1.2);
   animation.addFrame(scene);
   const playing = cv.Viewer.new("animation-viewer");
   await playing.play(animation);

Frames are snapshots; scenes remain reusable. Loop counts use ``bigint``.
Positions use ``Float32Array`` and RGB colors use ``Uint8Array``.

Images
------

.. code-block:: javascript

   const png = await viewer.takeScreenshot();
   const image = new Blob([png], {type: "image/png"});

Browser capture returns PNG bytes from the active canvas. Python and Rust also
provide scene-level offscreen image export, independent of window dimensions.
