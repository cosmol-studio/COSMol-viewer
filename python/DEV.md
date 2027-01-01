# Python development

All commands below run from the repository root. Development tooling requires
Python 3.11+, Rust, wasm-pack and a working native compiler/linker. Windows
requires Visual Studio C++ Build Tools and a Windows SDK. The published Python
package supports Python 3.9+; that is separate from the tooling requirement.

The native renderer uses a system monospace font for diagnostics by default.
Set `COSMOL_VIEWER_DIAGNOSTIC_FONT=1` when building the renderer to embed Hack.
Notebook overlays follow the separate WASM build described in `wasm/DEV.md`.

## Prepare the Python environment

Create a virtual environment, or use an existing environment of your choice:

```sh
python -m venv .venv
```

Activate it in Ubuntu Bash:

```sh
source .venv/bin/activate
```

Or in Windows PowerShell:

```powershell
.venv/Scripts/Activate.ps1
```

Install the build tools (`maturin`, `uv`), type checker (`basedpyright`), and
the published COSMolKit runtime dependency (`cosmolkit`) into that environment.
This does not install COSMol Viewer; the next section compiles and installs it.

```sh
python -m pip install "maturin==1.15.0" uv basedpyright "cosmolkit==0.7.0rc1"
```

## Build and install for development

First generate the browser assets embedded by the Python Notebook backend:

```sh
rustup target add wasm32-unknown-unknown
wasm-pack build wasm --target web --dev --no-opt --out-dir pkg --out-name cosmol_viewer_wasm --locked
```

This produces `wasm/pkg/cosmol_viewer_wasm.js` and
`wasm/pkg/cosmol_viewer_wasm_bg.wasm`. Python embeds these files during compilation;
its build does not invoke wasm-pack. npm package preparation is not required for
Python or Notebook use. See [WASM development](../wasm/DEV.md) for release flags.

## Generate and check declarations

From a fresh checkout, generate the stub after building the browser assets.
The first command installs the extractor matching the workspace PyO3 version
and runs it on the development extension.

```sh
python python/build.py --install-extractor
```

After changing bindings, regenerate the stub and run runtime, registry and
consumer type checks with the same command plus `--check`. Once the extractor
is installed, use:

```sh
python python/build.py --check
```

The generated `python/cosmol_viewer.pyi` is ignored by Git. The extension and
stub are also staged under `target/python-bindings/package/` for tests.
This step leaves the installed package unchanged. Keep declaration extraction
separate from release builds because release binaries strip inspection symbols.

## Install the development build

With the browser assets and stub ready, build the native renderer and install
the extension into the active environment:

```sh
python python/build_native_viewer.py
maturin develop --uv --locked --manifest-path python/Cargo.toml
python -c "import cosmol_viewer as cv; print(cv.__file__); print(cv.Scene())"
```

Direct maturin commands use the executable staged by
`build_native_viewer.py` in `python/cosmol_viewer_native/`. Rebuild it after
core or renderer changes. Rebuild the browser assets after Notebook or WASM
changes. Rerun the install after rebuilding assets or updating the bindings.

Native window lifecycle tests are opt-in. After the development install, run:

```sh
python python/tests/test_native_viewer.py --gui
```

## Build a release wheel

Build the release WASM assets first using [WASM development](../wasm/DEV.md#build-wasm),
then generate the stub once and build the release artifacts:

```sh
python python/build.py
python python/build_native_viewer.py --release
maturin build --release --locked --manifest-path python/Cargo.toml --out dist
```

The wheel is written to `dist/` and contains the extension, generated declarations
and native renderer. The Notebook assets are embedded in the extension.

## Install through pip

After generating the browser assets and stub in a checkout, pip can build
the native renderer and install the extension together:

```sh
python -m pip install --editable ./python
```

The PEP 517 backend stages the renderer and delegates packaging to maturin.
Rerun the install after Rust or embedded WASM changes. Published source
distributions already include the browser assets and generated stub, so
installing one requires no separate stub generation.
