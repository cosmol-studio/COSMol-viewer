use cosmol_viewer_core::{PostAntialiasing, RenderOptions as NativeOptions};
use pyo3::{exceptions::PyValueError, prelude::*};

/// Reusable interactive quality settings. Defaults preserve the original renderer.
#[pyclass(module = "cosmol_viewer", frozen)]
#[derive(Clone)]
pub struct RenderOptions {
    pub(crate) inner: NativeOptions,
}

#[pymethods]
impl RenderOptions {
    #[new]
    #[pyo3(signature = (*, render_scale=1.0, post_antialiasing="none"))]
    fn new(render_scale: f32, post_antialiasing: &str) -> PyResult<Self> {
        let post_antialiasing = match post_antialiasing {
            "none" => PostAntialiasing::None,
            "smaa" => PostAntialiasing::Smaa,
            _ => {
                return Err(PyValueError::new_err(
                    "post_antialiasing must be 'none' or 'smaa'",
                ));
            }
        };
        let inner = NativeOptions {
            render_scale,
            post_antialiasing,
        };
        inner.validate().map_err(PyValueError::new_err)?;
        Ok(Self { inner })
    }
    #[getter]
    fn render_scale(&self) -> f32 {
        self.inner.render_scale
    }
    #[getter]
    fn post_antialiasing(&self) -> &'static str {
        match self.inner.post_antialiasing {
            PostAntialiasing::None => "none",
            PostAntialiasing::Smaa => "smaa",
        }
    }
}
