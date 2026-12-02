//! Offscreen image projection and isolated renderer lifecycle.
use crate::input::ColorInput;
use crate::scene::Scene;
use cosmol_viewer_core::{
    Antialiasing as NativeAA, ImageBackground, ImageOptions as NativeOptions, ImageRenderer,
    scene::Scene as _Scene,
};
use pyo3::exceptions::{PyRuntimeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::PyBytes;
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};

/// Antialiasing for static images. Values are immutable and reusable.
#[pyclass(module = "cosmol_viewer", frozen)]
#[derive(Clone)]
pub struct Antialiasing {
    inner: NativeAA,
}

#[pymethods]
impl Antialiasing {
    #[staticmethod]
    fn auto() -> Self {
        Self {
            inner: NativeAA::Auto,
        }
    }
    #[staticmethod]
    fn none() -> Self {
        Self {
            inner: NativeAA::None,
        }
    }
    #[staticmethod]
    fn msaa(samples: u8) -> PyResult<Self> {
        Ok(Self {
            inner: NativeAA::msaa(samples).map_err(PyValueError::new_err)?,
        })
    }
    #[staticmethod]
    fn supersampling(scale: u8) -> PyResult<Self> {
        Ok(Self {
            inner: NativeAA::supersampling(scale).map_err(PyValueError::new_err)?,
        })
    }
}

/// Immutable final-image configuration, independent of interactive viewers.
#[pyclass(module = "cosmol_viewer", frozen)]
#[derive(Clone)]
pub struct ImageOptions {
    inner: NativeOptions,
}

#[pymethods]
impl ImageOptions {
    #[new]
    #[pyo3(signature = (*, width=800, height=600, background=None, antialiasing=None))]
    fn new(
        width: u32,
        height: u32,
        background: Option<BackgroundInput>,
        antialiasing: Option<&Antialiasing>,
    ) -> PyResult<Self> {
        let inner = NativeOptions::new(width, height)
            .background(image_background(background)?.into())
            .antialiasing(antialiasing.map_or(NativeAA::Auto, |aa| aa.inner));
        inner.validate().map_err(PyValueError::new_err)?;
        Ok(Self { inner })
    }
    #[getter]
    fn width(&self) -> u32 {
        self.inner.width()
    }
    #[getter]
    fn height(&self) -> u32 {
        self.inner.height()
    }
}

// Legacy calls still honor the existing sampling environment override. Explicit
// options are serialized verbatim into the isolated renderer, without process-global mutation.
#[derive(Serialize, Deserialize)]
struct RenderSettings {
    options: NativeOptions,
    legacy: bool,
}

fn settings(
    width: Option<u32>,
    height: Option<u32>,
    background: Option<BackgroundInput>,
    options: Option<&ImageOptions>,
    defaults: (u32, u32),
) -> PyResult<RenderSettings> {
    if let Some(options) = options {
        if width.is_some() || height.is_some() || background.is_some() {
            return Err(pyo3::exceptions::PyTypeError::new_err(
                "options cannot be combined with width, height or background",
            ));
        }
        return Ok(RenderSettings {
            options: options.inner.clone(),
            legacy: false,
        });
    }
    let options = NativeOptions::new(width.unwrap_or(defaults.0), height.unwrap_or(defaults.1))
        .background(image_background(background)?.into());
    options.validate().map_err(PyValueError::new_err)?;
    Ok(RenderSettings {
        options,
        legacy: true,
    })
}

fn render_png(scene: &_Scene, settings: &RenderSettings) -> Result<Vec<u8>, String> {
    if settings.legacy {
        ImageRenderer::render_png_bytes_with_background(
            scene,
            settings.options.width(),
            settings.options.height(),
            settings.options.image_background(),
        )
    } else {
        scene.to_png(&settings.options)
    }
}

#[pymethods]
impl Scene {
    /// Render a PNG independently of any interactive Viewer. Pass ImageOptions
    /// for explicit quality settings; otherwise dimensions default to 800x600.
    /// options cannot be combined with width, height or background.
    #[pyo3(signature = (path, width=None, height=None, background=None, *, options=None))]
    pub fn save_image(
        &self,
        path: PathBuf,
        width: Option<u32>,
        height: Option<u32>,
        background: Option<BackgroundInput>,
        options: Option<&ImageOptions>,
    ) -> PyResult<()> {
        let settings = settings(width, height, background, options, (800, 600))?;
        let path = absolutize_output_path(&path)?;
        if !render_images_in_child_process() {
            match render_png(&self.inner, &settings) {
                Ok(bytes) => {
                    return std::fs::write(path, bytes)
                        .map_err(|e| PyRuntimeError::new_err(e.to_string()));
                }
                Err(error) if !should_retry_image_render_in_child_process(&error) => {
                    return Err(PyRuntimeError::new_err(format!(
                        "Error saving image: {error}"
                    )));
                }
                Err(_) => {}
            }
        }
        render_scene_in_child_process(&self.inner, &path, &settings, false)
    }

    /// Return PNG bytes. Uses the same options and rendering path as save_image.
    #[pyo3(signature = (width=None, height=None, background=None, *, options=None))]
    pub fn to_png<'py>(
        &self,
        py: Python<'py>,
        width: Option<u32>,
        height: Option<u32>,
        background: Option<BackgroundInput>,
        options: Option<&ImageOptions>,
    ) -> PyResult<Bound<'py, PyBytes>> {
        let settings = settings(width, height, background, options, (800, 600))?;
        let bytes = render_bytes(&self.inner, &settings)?;
        Ok(PyBytes::new(py, &bytes))
    }

    /// Display a static PNG in IPython. Defaults to 1200x900 without options.
    #[pyo3(signature = (width=None, height=None, background=None, *, options=None))]
    pub fn display(
        &self,
        py: Python,
        width: Option<u32>,
        height: Option<u32>,
        background: Option<BackgroundInput>,
        options: Option<&ImageOptions>,
    ) -> PyResult<()> {
        let settings = settings(width, height, background, options, (1200, 900))?;
        let bytes = render_bytes(&self.inner, &settings)?;
        let display = py.import("IPython.display")?;
        let image = display
            .getattr("Image")?
            .call1((PyBytes::new(py, &bytes),))?;
        display.call_method1("display", (image,))?;
        Ok(())
    }

    #[staticmethod]
    fn _render_json_to_png_file(
        json_path: &str,
        output_path: PathBuf,
        settings_json: &str,
    ) -> PyResult<()> {
        let json = std::fs::read_to_string(json_path)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        let scene: _Scene =
            serde_json::from_str(&json).map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        let settings: RenderSettings = serde_json::from_str(settings_json)
            .map_err(|e| PyValueError::new_err(e.to_string()))?;
        settings.options.validate().map_err(PyValueError::new_err)?;
        let bytes = render_png(&scene, &settings).map_err(PyRuntimeError::new_err)?;
        std::fs::write(output_path, bytes).map_err(|e| PyRuntimeError::new_err(e.to_string()))
    }
}

fn render_bytes(scene: &_Scene, settings: &RenderSettings) -> PyResult<Vec<u8>> {
    if !render_images_in_child_process() {
        match render_png(scene, settings) {
            Ok(bytes) => return Ok(bytes),
            Err(error) if !should_retry_image_render_in_child_process(&error) => {
                return Err(PyRuntimeError::new_err(format!(
                    "Error rendering image: {error}"
                )));
            }
            Err(_) => {}
        }
    }
    render_scene_to_png_bytes_in_child_process(scene, settings)
}

fn render_scene_in_child_process(
    scene: &_Scene,
    output_path: &Path,
    settings: &RenderSettings,
    remove_output_on_error: bool,
) -> PyResult<()> {
    let scene_path = unique_temp_path("cosmol_viewer_scene", "json")?;
    let file = std::fs::File::create(&scene_path)
        .map_err(|err| PyRuntimeError::new_err(format!("Error writing scene JSON: {err}")))?;
    let mut writer = BufWriter::new(file);
    serde_json::to_writer(&mut writer, scene)
        .map_err(|err| PyRuntimeError::new_err(format!("Error serializing scene: {err}")))?;
    writer
        .flush()
        .map_err(|err| PyRuntimeError::new_err(format!("Error writing scene JSON: {err}")))?;
    drop(writer);

    let output_path = absolutize_output_path(output_path)?;
    let script = concat!(
        "import os\n",
        "import sys\n",
        "from cosmol_viewer import Scene\n",
        "Scene._render_json_to_png_file(sys.argv[1], sys.argv[2], sys.argv[3])\n",
        // The process exists solely to isolate native rendering. Once the PNG
        // is complete, skip Python extension and Mesa process-exit teardown.
        "os._exit(0)\n",
    );
    let settings_json = serde_json::to_string(settings).map_err(|err| {
        PyRuntimeError::new_err(format!("Error serializing image options: {err}"))
    })?;

    let python_exe = std::env::current_exe().map_err(|err| {
        PyRuntimeError::new_err(format!("Error locating Python executable: {err}"))
    })?;
    let arguments = ChildRenderArguments {
        script,
        scene_path: &scene_path,
        output_path: &output_path,
        settings_json: &settings_json,
    };
    let colab = is_google_colab_environment();
    let output = run_image_renderer(&python_exe, &arguments, colab)?;

    let _ = std::fs::remove_file(scene_path);

    if output.status.success() {
        return Ok(());
    }

    if remove_output_on_error {
        let _ = std::fs::remove_file(&output_path);
    }

    Err(PyRuntimeError::new_err(format!(
        "Image renderer failed.\n{}",
        format_child_failure("image renderer", &output)
    )))
}

struct ChildRenderArguments<'a> {
    script: &'a str,
    scene_path: &'a Path,
    output_path: &'a Path,
    settings_json: &'a str,
}

fn run_image_renderer(
    python_exe: &Path,
    arguments: &ChildRenderArguments<'_>,
    colab: bool,
) -> PyResult<Output> {
    let mut command = Command::new(python_exe);
    command
        .arg("-c")
        .arg(arguments.script)
        .arg(arguments.scene_path)
        .arg(arguments.output_path)
        .arg(arguments.settings_json);

    configure_colab_render_environment(&mut command, colab, |name| std::env::var_os(name));

    command
        .output()
        .map_err(|err| PyRuntimeError::new_err(format!("Error launching image renderer: {err}")))
}

fn configure_colab_render_environment(
    command: &mut Command,
    colab: bool,
    mut get_var: impl FnMut(&str) -> Option<OsString>,
) {
    if !colab {
        return;
    }

    if get_var("LIBGL_ALWAYS_SOFTWARE").is_none() {
        command.env("LIBGL_ALWAYS_SOFTWARE", "1");
    }
    // Colab's llvmpipe JIT can crash inside Mesa even with a single-sample
    // framebuffer. Softpipe is slower but stays isolated and deterministic.
    if get_var("GALLIUM_DRIVER").is_none() {
        command.env("GALLIUM_DRIVER", "softpipe");
    }
    command.env("COSMOL_VIEWER_OFFSCREEN_TRACE", "1");
}

fn format_child_failure(label: &str, output: &Output) -> String {
    format!(
        "{label} failed with status {}.\nstdout:\n{}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn render_scene_to_png_bytes_in_child_process(
    scene: &_Scene,
    settings: &RenderSettings,
) -> PyResult<Vec<u8>> {
    let output_path = unique_temp_path("cosmol_viewer_image", "png")?;
    render_scene_in_child_process(scene, &output_path, settings, true)?;
    let bytes = std::fs::read(&output_path)
        .map_err(|err| PyRuntimeError::new_err(format!("Error reading rendered image: {err}")))?;
    let _ = std::fs::remove_file(output_path);
    Ok(bytes)
}

fn render_images_in_child_process() -> bool {
    std::env::var("COSMOL_VIEWER_RENDER_ISOLATED")
        .map(|value| environment_flag_enabled(&value))
        .unwrap_or_else(|_| is_google_colab_environment())
}

fn environment_flag_enabled(value: &str) -> bool {
    matches!(
        value.to_ascii_lowercase().as_str(),
        "1" | "true" | "yes" | "on"
    )
}

fn is_google_colab_environment() -> bool {
    is_google_colab_environment_with(|name| std::env::var_os(name))
}

fn is_google_colab_environment_with(mut get_var: impl FnMut(&str) -> Option<OsString>) -> bool {
    const COLAB_MARKERS: [&str; 4] = [
        "COLAB_RELEASE_TAG",
        "COLAB_BACKEND_VERSION",
        "COLAB_JUPYTER_TRANSPORT",
        "COLAB_GPU",
    ];

    COLAB_MARKERS.iter().any(|name| get_var(name).is_some())
}

fn should_retry_image_render_in_child_process(error: &str) -> bool {
    error.contains("EventLoop can't be recreated")
        || error.contains("Offscreen rendering could not create its GL bootstrap event loop")
}

#[cfg(test)]
mod environment_tests {
    use super::{
        configure_colab_render_environment, environment_flag_enabled,
        is_google_colab_environment_with,
    };
    use std::collections::HashMap;
    use std::ffi::OsString;
    use std::process::Command;

    #[test]
    fn parses_enabled_environment_flags() {
        for value in ["1", "true", "TRUE", "yes", "ON"] {
            assert!(environment_flag_enabled(value));
        }
        for value in ["0", "false", "no", "off", "invalid"] {
            assert!(!environment_flag_enabled(value));
        }
    }

    #[test]
    fn detects_google_colab_from_runtime_markers() {
        for marker in [
            "COLAB_RELEASE_TAG",
            "COLAB_BACKEND_VERSION",
            "COLAB_JUPYTER_TRANSPORT",
            "COLAB_GPU",
        ] {
            let environment = HashMap::from([(marker, OsString::from("present"))]);
            assert!(is_google_colab_environment_with(|name| environment
                .get(name)
                .cloned()));
        }
    }

    #[test]
    fn does_not_treat_a_regular_notebook_as_google_colab() {
        let environment = HashMap::from([("JPY_PARENT_PID", OsString::from("123"))]);
        assert!(!is_google_colab_environment_with(|name| environment
            .get(name)
            .cloned()));
    }

    #[test]
    fn configures_safe_colab_software_rendering_defaults() {
        let mut command = Command::new("python");
        configure_colab_render_environment(&mut command, true, |_| None);

        let configured = command
            .get_envs()
            .map(|(name, value)| {
                (
                    name.to_string_lossy().into_owned(),
                    value.map(|value| value.to_string_lossy().into_owned()),
                )
            })
            .collect::<HashMap<_, _>>();
        assert_eq!(
            configured.get("LIBGL_ALWAYS_SOFTWARE"),
            Some(&Some("1".to_owned()))
        );
        assert_eq!(
            configured.get("GALLIUM_DRIVER"),
            Some(&Some("softpipe".to_owned()))
        );
        assert_eq!(
            configured.get("COSMOL_VIEWER_OFFSCREEN_TRACE"),
            Some(&Some("1".to_owned()))
        );
    }

    #[test]
    fn preserves_explicit_colab_renderer_selection() {
        let environment = HashMap::from([
            ("LIBGL_ALWAYS_SOFTWARE", OsString::from("0")),
            ("GALLIUM_DRIVER", OsString::from("llvmpipe")),
        ]);
        let mut command = Command::new("python");
        configure_colab_render_environment(&mut command, true, |name| {
            environment.get(name).cloned()
        });

        let configured_names = command
            .get_envs()
            .map(|(name, _)| name.to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        assert!(!configured_names.contains(&"LIBGL_ALWAYS_SOFTWARE".to_owned()));
        assert!(!configured_names.contains(&"GALLIUM_DRIVER".to_owned()));
        assert!(configured_names.contains(&"COSMOL_VIEWER_OFFSCREEN_TRACE".to_owned()));
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
enum StaticImageBackground {
    Scene,
    Color([f32; 4]),
}

impl From<StaticImageBackground> for ImageBackground {
    fn from(background: StaticImageBackground) -> Self {
        match background {
            StaticImageBackground::Scene => ImageBackground::Scene,
            StaticImageBackground::Color(color) => ImageBackground::Color(color),
        }
    }
}

/// Input variants drive both runtime extraction and official type annotations.
#[derive(FromPyObject)]
pub enum BackgroundInput {
    Color(ColorInput),
    RgbaBytes([i64; 4]),
    RgbaFloat([f64; 4]),
}

impl BackgroundInput {
    fn into_background(self) -> PyResult<StaticImageBackground> {
        match self {
            Self::Color(ColorInput::Hex(value)) => {
                match value.trim().to_ascii_lowercase().as_str() {
                    "scene" | "default" => return Ok(StaticImageBackground::Scene),
                    "transparent" | "none" => return Ok(StaticImageBackground::Color([0.0; 4])),
                    _ => {}
                }
                if let Some(color) = parse_hex_background(&value)? {
                    return Ok(StaticImageBackground::Color(color));
                }
                let color = ColorInput::Hex(value).into_color()?.0;
                Ok(StaticImageBackground::Color([
                    color.x, color.y, color.z, 1.0,
                ]))
            }
            Self::Color(color) => {
                let color = color.into_color()?.0;
                Ok(StaticImageBackground::Color([
                    color.x, color.y, color.z, 1.0,
                ]))
            }
            Self::RgbaBytes(values) => Ok(StaticImageBackground::Color([
                py_color_channel_to_f32(values[0])?,
                py_color_channel_to_f32(values[1])?,
                py_color_channel_to_f32(values[2])?,
                py_color_channel_to_f32(values[3])?,
            ])),
            Self::RgbaFloat(values) => Ok(StaticImageBackground::Color([
                py_float_channel_to_f32(values[0])?,
                py_float_channel_to_f32(values[1])?,
                py_float_channel_to_f32(values[2])?,
                py_float_channel_to_f32(values[3])?,
            ])),
        }
    }
}

fn image_background(background: Option<BackgroundInput>) -> PyResult<StaticImageBackground> {
    background.map_or(
        Ok(StaticImageBackground::Scene),
        BackgroundInput::into_background,
    )
}

fn parse_hex_background(value: &str) -> PyResult<Option<[f32; 4]>> {
    let hex = value.trim().trim_start_matches('#');
    if !hex.is_ascii() || (hex.len() != 6 && hex.len() != 8) {
        return Ok(None);
    }

    let parse = |range: std::ops::Range<usize>| {
        u8::from_str_radix(&hex[range], 16).map_err(|err| {
            PyValueError::new_err(format!("Invalid hex background color '{value}': {err}"))
        })
    };
    let r = parse(0..2)? as f32 / 255.0;
    let g = parse(2..4)? as f32 / 255.0;
    let b = parse(4..6)? as f32 / 255.0;
    let a = if hex.len() == 8 {
        parse(6..8)? as f32 / 255.0
    } else {
        1.0
    };
    Ok(Some([r, g, b, a]))
}

fn py_color_channel_to_f32(value: i64) -> PyResult<f32> {
    if !(0..=255).contains(&value) {
        return Err(PyValueError::new_err(format!(
            "Background color channel {value} out of range [0, 255]"
        )));
    }
    Ok(value as f32 / 255.0)
}

fn py_float_channel_to_f32(value: f64) -> PyResult<f32> {
    if !(0.0..=1.0).contains(&value) {
        return Err(PyValueError::new_err(format!(
            "Background float channel {value} out of range [0.0, 1.0]"
        )));
    }
    Ok(value as f32)
}

fn unique_temp_path(prefix: &str, extension: &str) -> PyResult<PathBuf> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|err| PyRuntimeError::new_err(format!("System clock error: {err}")))?
        .as_nanos();
    Ok(std::env::temp_dir().join(format!(
        "{}_{}_{}.{}",
        prefix,
        std::process::id(),
        nanos,
        extension
    )))
}

fn absolutize_output_path(path: &Path) -> PyResult<PathBuf> {
    if path.is_absolute() {
        Ok(path.to_path_buf())
    } else {
        std::env::current_dir()
            .map(|cwd| cwd.join(path))
            .map_err(|err| PyRuntimeError::new_err(format!("Error resolving output path: {err}")))
    }
}
