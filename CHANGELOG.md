# Changelog

<!-- release-header:start -->
<h1 align="center">
  <a href="https://viewer.cosmol.org/">
    <img src="https://obj.cosmol.net/cosmol/readme/cosmol-viewer.png" alt="COSMol Viewer" width="100%" />
  </a>
</h1>
<!-- release-header:end -->

<!-- release-footer:start -->
---

<p align="center">
  <a href="https://viewer.cosmol.org/">Documentation</a> ·
  <a href="https://tools.cosmol.org/">Web tools</a> ·
  <a href="https://crates.io/crates/cosmol_viewer">Rust</a> ·
  <a href="https://pypi.org/project/cosmol-viewer/">Python</a> ·
  <a href="https://www.npmjs.com/package/@cosmol-studio/cosmol-viewer">JavaScript</a> ·
  <a href="https://github.com/cosmol-studio/COSMol-viewer">Source</a>
</p>
<!-- release-footer:end -->

All notable changes to COSMol Viewer are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project uses [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

The manually triggered GitHub Release workflow uses an unreleased `v*` tag on
the selected commit. Move completed entries from `Unreleased` into a dated
version section for each release. The workflow combines the release header,
matching version section and release footer.

## [Unreleased]

## [0.7.0] - 2027-01-01

Changes since 0.6.6 apply to Rust, Python and JavaScript unless noted otherwise.

### Added

- Anchor depth cueing to a fixed point with `set_depth_cue_relative_to`
  (`setDepthCueRelativeTo` in JavaScript). With offsets of 5 and 20, fading starts
  5 coordinate units behind the point along the viewing direction and reaches
  the cue color at 20. Negative offsets start in front of the point. Scene
  scaling is applied automatically, and adding distant objects leaves the
  range unchanged. Enable depth cueing separately. Use `set_depth_cue_range`
  or `setDepthCueRange` to return to scene fractions.
- Choose a `BondPolicy` for stick and ball-and-stick displays. `Induced` draws
  bonds only between selected atoms, useful for isolated pockets. `Partition`
  draws the half next to each selected atom so complementary selections meet
  at bond midpoints. The defaults remain `Induced` for molecule atoms and
  `Partition` for protein atoms. Explicitly selected bonds remain complete.
- Recreate the README banner with the [Python example](https://github.com/cosmol-studio/COSMol-viewer/blob/main/cosmol_viewer/examples/banner.py).
  It overlays the open and closed conformations of adenylate kinase (4AKE
  and 1AKE) and exports a self-contained SVG and a 3200 × 1040 PNG.

### Breaking changes

- Rust's `DepthCue.start` and `DepthCue.end` fields move into `DepthCue.range`.
  Use `DepthCueRange::SceneFraction` or `DepthCueRange::RelativeToPoint`.
  Regenerate saved scene JSON and Notebook payloads from the original scripts.
  The new format has no automatic migration for older depth cue data.
- Scene scale must be finite and positive. Rust's `set_scale` now panics on
  invalid values, and Python raises `ValueError`. JavaScript already enforced
  this constraint.

### Changed

- Upgrade COSMolKit from 0.6.6 to 0.7.0 across Rust, Python and npm. Use
  matching COSMolKit versions when transferring molecules and proteins.
- FPS and camera overlays now use host, system or browser fonts by default.
  Enable the `diagnostic-font` Cargo feature to embed Hack.
- Python builds now generate type declarations once from the development
  extension and reuse them in wheels, editable installs and source distributions.
- Include the SMAA and ChimeraX surface code notices and LGPL 2.1 text in
  the license file.

## [0.7.0-rc.1] - 2027-01-01

### Added

- Add global point-relative depth cue ranges in Rust, Python and JavaScript.
  Signed camera-axis offsets use original coordinates, account for scene scale,
  and remain independent of scene bounds. Existing range setters select the
  scene-fraction mode; defaults are unchanged. Serialized depth cue data now
  uses an explicit range enum, without migration of older scene data.

### Changed

- Align COSMolKit dependencies to `0.7.0-rc.1` across Rust, Python and npm,
  including the documentation site, browser example, development environments
  and CI packaging.
- Generate Python declarations from the development extension and reuse them
  in wheels, editable installs and source distributions.
- Include the bundled SMAA and ChimeraX surface code notices and LGPL 2.1 text.

## [0.6.7-rc.2] - 2026-12-27

### Changed

- Stop enabling eframe's four bundled fonts by default. FPS and camera overlays
  use host, system or browser fonts. The optional `diagnostic-font` Cargo feature
  embeds Hack for those overlays.

## [0.6.7-rc.1] - 2026-12-27

### Added

- Choose `BondPolicy.Induced` for pocket displays to omit bonds to hidden atoms,
  or `BondPolicy.Partition` to join complementary selections at bond midpoints.
  Stick and BallAndStick retain the existing defaults for protein and molecule
  atoms in Rust, Python and JavaScript.

## [0.6.6] - 2026-12-20

### Added

- Control interactive rendering quality with independent 1–4× render scaling
  and optional SMAA in Rust, Python and JavaScript.
- Use orthographic projection in interactive views and exported images, with
  automatic framing or an explicit vertical span.
- Explore live scenes in the [Gallery](https://viewer.cosmol.org/gallery)
  and open their source examples on GitHub.
- The protein representation examples now save each panel separately
  alongside the composite image.

### Changed

- Align Rust, Python and npm dependencies with COSMolKit 0.6.6 for binary
  transfers.

### Fixed

- Restore default lighting when switching to a scene without custom lights.
  Interpolated frames retain the source frame's lighting.
- Stabilize silhouette thickness as flat molecules rotate by fitting the depth
  range to the padded scene bounding sphere. This can reduce excess internal
  outlines in face-on views without changing the requested outline width.

## [0.6.6-rc.6] - 2026-12-19

### Fixed

- Restore default lighting when switching to a scene without custom lights.
  Interpolated frames retain the source frame's lighting.

### Changed

- Align Rust, npm and Python with COSMolKit 0.6.6 RC6 for binary transfers.

### Added

- Add orthographic projection for interactive viewers and image export, with
  an explicit vertical span or automatic framing at the camera target.

## [0.6.6-rc.1] - 2026-12-10

### Changed

- Upgrade COSMolKit to `0.6.6-rc.1` across Rust and JavaScript, and
  `0.6.6rc1` for Python; align CI, documentation, examples and dependency locks.

### Added

- Add interactive `RenderOptions`: independent 1–4x render scaling and optional
  SMAA for Rust, Python/native/Notebook and Web viewers. Web startup accepts an
  optional options dictionary. Defaults preserve the original rendering path;
  scene updates and animation retain the settings, while outlines keep their
  logical width and screenshots retain their canvas dimensions.

## [0.6.5] - 2026-12-02

### Added

- Add reusable `ImageOptions` and `Antialiasing` settings for Rust and Python
  image exports, covering dimensions, backgrounds, MSAA and supersampling.
  `Scene.save_image` and `Scene.to_png` share the same options; Rust gains
  these scene-level export methods alongside the existing renderer API.

### Changed

- Upgrade COSMolKit to 0.6.5 across Rust, Python, JavaScript and documentation
  builds, keeping the native and browser transfer formats on the same version.
- Preserve the concrete Rust molecular style type when calling `colors`, so
  palette, bond-order and material methods can be chained in any order.
  Molecular styles and `Representation` now implement `Clone` rather than
  `Copy`; explicitly clone a style when reusing it after a consuming call.
- Reduce rendering overhead by sharing identical effective silhouette styles,
  conservatively skipping depth neighborhoods that cannot produce edges, and
  ending uniform-style searches once full coverage is established.
- Reduce geometry copying during surface generation and scene batching, cache
  shader uniform locations, and stream isolated-renderer scene JSON through
  buffered output instead of allocating a complete intermediate string.
- Trim unused dependency features and runtime dependencies.
- Build `cp39-abi3` and `cp312-abi3` Python wheels for eight platform targets:
  Windows and macOS on x86-64 and ARM64, plus Linux glibc and musl on both
  architectures. Restore native Windows ARM64 wheel builds.
- Add the published 0.6.4 documentation archive to the version switcher.

### Fixed

- Keep native 4x MSAA active when silhouettes are enabled, including local
  styles and transparent layers. Explicit MSAA image exports also support
  silhouettes without disabling antialiasing.
- Keep silhouette widths consistent across zoom levels and high-DPI displays,
  using logical pixels in interactive viewers and output pixels in static
  images, with smooth coverage for fractional widths.
- Store binding defaults on their language projections so Python parameters,
  including `Scene.set_multishadow`, are checked against their exposed
  signatures rather than the underlying Rust signature.
- Ensure Windows release compatibility patches are applied when dependency
  copies reside inside Git-ignored `target` directories.

### Removed

- Remove Anaconda package deployment and its README badge; Python releases
  continue through the wheel and source-distribution publishing workflow.

[Full comparison v0.6.4...v0.6.5](https://github.com/cosmol-studio/COSMol-viewer/compare/v0.6.4...v0.6.5)

## [0.6.4] - 2026-11-27

### Added

- Add depth-based silhouettes for entire scenes and individual shapes or
  displays in Rust, Python, and JavaScript. Silhouettes work with molecular
  styles, protein cartoons, and surfaces, with configurable color and width.
- Add opt-in Multishadow ambient occlusion for creases, overlapping ribbons, and
  pockets. The direction count is configurable from 8 to 64, and camera motion
  reuses the shadow maps.
- Add `show_bond_order` / `showBondOrder` to Stick and BallAndStick styles.
  Disabling bond-order rendering draws a single stick per bond, including
  aromatic and multiple bonds.
- Add Rust and Python examples for comparing protein representations, flat
  lighting, and ligand binding-site illustrations. The browser example
  demonstrates scene silhouettes and Multishadow.

### Changed

- Replace the molecular `outline` style method with `silhouettes`. Migrate
  calls to `silhouettes(color, width)` and set the new width in output pixels.
- Upgrade COSMolKit to 0.6.4 across Rust, Python, and JavaScript.
- Add the published 0.6.3 documentation archive to the version switcher.

### Fixed

- Isolate Windows IPC directories per Viewer session and allow the renderer
  process to exit cleanly. Windows wheels also correct simulated socket
  removal to avoid spurious file-permission errors from iceoryx2.

[Full comparison v0.6.3...v0.6.4](https://github.com/cosmol-studio/COSMol-viewer/compare/v0.6.3...v0.6.4)

## [0.6.3] - 2026-11-21

### Added

- Render COSMolKit proteins directly with BallAndStick or Stick styles in Rust,
  Python and JavaScript, reusing the molecular renderer. Chemical graph conversion
  runs in Rust through CK, preserves atoms and coordinates, disables sanitization
  and hydrogen removal, and uses CK proximity bonding to supplement connectivity.
- Add source-bound `filter_ids` / `filterIds`, `residue_ids` / `residueIds`,
  `sidechain` and `difference` selection operations across all three bindings.
  Residue IDs are zero-based CK IDs; sidechain selection includes heavy atoms only.
- Add Rust, Python and browser examples for continuous Cartoon residue highlighting
  and protein Stick displays with default element colors and highlighted side chains.
- Add reusable `MoleculeColors` in Rust, Python and JavaScript. A scene palette
  sets default element colors, and individual displays can share or override
  colors by atom ID. The examples compare custom and built-in colors.
- Export Rust embedding APIs from `cosmol_viewer` and use them in the Dioxus
  documentation homepage, with a rotating structure and interactive examples
  for docking, conformers, protein interfaces and structural comparison.

### Changed

- Share converted protein chemical graphs between live molecular displays, and
  release cached data when the last display is dropped.
- Compute Cartoon geometry from complete chains and share that computation between
  live displays with identical protein inputs, including differently colored selections.
  Displays retain their own selected mesh patches and materials.
- Upgrade Rust, Python and npm dependencies to COSMolKit 0.6.3. The Viewer npm
  entry uses COSMolKit's automatic WASM initialization.
- Upgrade the Viewer WASM bindings and SVG build dependencies.

### Fixed

- Preserve Cartoon continuity across residue selection boundaries instead of
  introducing independent spline endpoints and caps for each subset.
- Preserve cross-selection protein bonds in BallAndStick and Stick displays by
  partitioning full-topology bond geometry at bond midpoints.
- Apply the scene model and normal matrices when updating geometry, so framing
  follows changes such as switching from a docking pocket to the full receptor.

[Full comparison v0.6.2...v0.6.3](https://github.com/cosmol-studio/COSMol-viewer/compare/v0.6.2...v0.6.3)

## [0.6.2] - 2026-11-09

### Changed

- Rename the Rust and Python interactive scene entry point from `Viewer.open`
  to `Viewer.show` (`Viewer::show` in Rust); JavaScript keeps instance `render`.
- Upgrade Rust, Python and npm COSMolKit dependencies to 0.6.2.
- Default all atom selections to Sphere; whole molecules retain BallAndStick
  and whole proteins retain Cartoon.
- Initialize CK and Viewer WASM automatically through the npm entry point.
- Separate browser canvas binding from rendering and animation playback with
  `Viewer.new(canvasId)`, `viewer.render(scene)` and `viewer.play(animation)`.
- Align documentation and release workflows with COSMolKit, including version
  switching, shared Python/JavaScript Quick Start examples and Conda publishing.
- Use the MIT license across project distributions.

### Fixed

- Release unused imported sources when scene content is replaced or removed,
  while preserving references held by selections and other scene content.
- Preserve imported source ownership when cloning and merging browser scenes.

## [0.6.0-rc.1] - 2026-11-02

### Added

- Source-bound molecule/protein selections and independent display styles for
  Rust, Python and JavaScript, including named scene projections and source-based
  camera centering.
- A runnable browser example covering molecular and protein displays, selection
  highlighting, scene updates, animation and PNG screenshots. It installs the
  local Viewer build as an ordinary npm dependency.

### Changed

- Scientific objects now come directly from COSMolKit 0.6.0. Removed the viewer's
  Molecule/Protein wrappers; geometry generation is shared across all bindings.
- Rendering reads stored coordinates without implicit chemical transformations.
  Multiple molecular conformers require explicit selection.
- Python and JavaScript validate source identity and changed rendering inputs
  before inserting or replacing displays.
- Notebook bootstrapping uses a self-contained bundle of the generated browser
  module; public JavaScript callers retain the typed Scene and Animation APIs.

### Fixed

- Aligned publishing with COSMolKit: validate matching Rust/Python/WASM versions,
  build wheels in a shared platform matrix, and publish packages only for matching
  version tags or explicitly requested dev/RC builds.
- GitHub Releases are created separately on demand, preserve existing releases,
  accept equivalent Cargo/Python RC versions, and mark prereleases correctly.
- Notebook command tests pass large payloads through stdin instead of exceeding
  the Windows command-line length limit.

## [0.3.0] - 2026-08-28

### Changed

- Updated the COSMolKit integration from `0.2.12` to `0.3.0`.
- Converted COSMolKit's double-precision protein coordinates at the import
  boundary to the viewer's single-precision geometry representation.
- GitHub Releases now wait for the corresponding tag-triggered publish
  workflow to complete successfully before they are created.
- Updated the Rust workspace and Python package versions to `0.3.0` and
  refreshed transitive dependencies.

## [0.2.26] - 2026-08-23

### Added

- Added `Animation.to_payload()` for exporting compressed animation data for
  direct browser playback through `WebHandle.initiate_viewer_and_play`.
- Added an explicit `CMV1:` animation payload format marker and decoder
  support for both versioned and legacy unprefixed animation payloads.

### Changed

- Animation payload serialization now prepares a cloned animation, preserving
  the Python animation object and its scenes for later use.
- Expanded the Python API documentation for animation payload export and
  browser playback.
- Updated workspace and Python package metadata to version `0.2.26` and
  refreshed the lockfile dependencies.

### Fixed

- Kept the Linux EGL loader resident for the process lifetime to avoid native
  crashes caused by unloading the GL library while offscreen rendering state
  is still being released.
- Made isolated offscreen rendering exit cleanly after the image has been
  written, avoiding Python/Mesa teardown crashes in headless environments.

## [0.2.25] - 2026-08-20

### Added

- Added an isolated Mesa softpipe rendering profile for Colab and detailed
  offscreen EGL/GL stage tracing for native crash diagnostics.
- Added a complete Sphinx/Furo documentation site covering installation,
  scenes, camera and lighting controls, molecule representations, protein
  surfaces, geometric shapes, static rendering, interactive viewers,
  animation, Rust usage, and the generated Python API reference.
- Added strict documentation builds and GitHub Pages deployment for changes on
  the main branch.
- Added a dedicated GitHub Release workflow that validates release versions and
  uses the matching changelog section as the release notes.

### Changed

- Single-sample offscreen rendering now explicitly disables OpenGL
  multisampling so framebuffer configuration and GL state remain consistent.
- Updated COSMolKit integration from 0.2.11 to 0.2.12.
- Updated Rust dependencies used for spatial indexing, asset generation, and
  Linux dynamic loading.

### Fixed

- Fixed Google Colab static rendering crashes caused by Mesa llvmpipe even
  after the framebuffer had fallen back to a single sample.
- Fixed the documentation workflow's mismatched source and upload paths and
  prevented pull requests from deploying GitHub Pages.

[0.2.25]: https://github.com/cosmol-studio/COSMol-viewer/compare/v0.2.24...v0.2.25
[0.2.26]: https://github.com/cosmol-studio/COSMol-viewer/compare/v0.2.25...v0.2.26

[0.3.0]: https://github.com/cosmol-studio/COSMol-viewer/compare/v0.2.26...v0.3.0

[0.6.3]: https://github.com/cosmol-studio/COSMol-viewer/compare/v0.6.2...v0.6.3
