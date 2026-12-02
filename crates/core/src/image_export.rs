//! Final-image options and Scene export entrypoints.
use crate::{ImageBackground, ImageRenderer, Scene};

/// Antialiasing for a final image, independent of interactive window settings.
#[derive(Clone, Copy, Debug, Default, serde::Serialize, serde::Deserialize)]
pub enum Antialiasing {
    #[default]
    Auto,
    None,
    Msaa {
        samples: u8,
    },
    Supersampling {
        scale: u8,
    },
}

impl Antialiasing {
    pub fn msaa(samples: u8) -> Result<Self, String> {
        let value = Self::Msaa { samples };
        value.validate()?;
        Ok(value)
    }
    pub fn supersampling(scale: u8) -> Result<Self, String> {
        let value = Self::Supersampling { scale };
        value.validate()?;
        Ok(value)
    }
    pub(crate) fn validate(self) -> Result<(), String> {
        match self {
            Self::Msaa { samples } if ![2, 4, 8, 16].contains(&samples) => {
                Err("MSAA samples must be 2, 4, 8 or 16".into())
            }
            Self::Supersampling { scale } if !(2..=4).contains(&scale) => {
                Err("Supersampling scale must be 2, 3 or 4".into())
            }
            _ => Ok(()),
        }
    }
}

/// Reusable final-image settings. Explicit options do not read sampling environment overrides.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct ImageOptions {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) background: ImageBackground,
    pub(crate) antialiasing: Antialiasing,
}
impl Default for ImageOptions {
    fn default() -> Self {
        Self::new(800, 600)
    }
}
impl ImageOptions {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            background: ImageBackground::Scene,
            antialiasing: Antialiasing::Auto,
        }
    }
    pub fn background(mut self, background: ImageBackground) -> Self {
        self.background = background;
        self
    }
    pub fn antialiasing(mut self, antialiasing: Antialiasing) -> Self {
        self.antialiasing = antialiasing;
        self
    }
    pub fn image_background(&self) -> ImageBackground {
        self.background
    }
    pub fn width(&self) -> u32 {
        self.width
    }
    pub fn height(&self) -> u32 {
        self.height
    }
    pub fn validate(&self) -> Result<(), String> {
        if self.width == 0 || self.height == 0 {
            return Err("width and height must be non-zero".into());
        }
        self.antialiasing.validate()?;
        if let ImageBackground::Color(color) = self.background {
            if !color
                .iter()
                .all(|v| v.is_finite() && (0.0..=1.0).contains(v))
            {
                return Err("Image background components must be finite and in 0..=1".into());
            }
        }
        let scale = match self.antialiasing {
            Antialiasing::Supersampling { scale } => u32::from(scale),
            _ => 1,
        };
        let width = self
            .width
            .checked_mul(scale)
            .ok_or("Image width overflow")?;
        let height = self
            .height
            .checked_mul(scale)
            .ok_or("Image height overflow")?;
        if width == 0 || height == 0 || width > i32::MAX as u32 || height > i32::MAX as u32 {
            return Err("Image dimensions must be positive and fit the renderer".into());
        }
        (width as usize)
            .checked_mul(height as usize)
            .and_then(|n| n.checked_mul(4))
            .ok_or("Image buffer size overflow")?;
        Ok(())
    }
}

impl Scene {
    /// Save a final image. Pass `None` for 800x600 defaults or borrow reusable options.
    ///
    /// ```no_run
    /// use cosmol_viewer_core::{scene::Scene, ImageOptions, Antialiasing, ImageBackground};
    /// # fn example() -> Result<(), String> {
    /// let scene = Scene::new();
    /// let options = ImageOptions::new(1600, 1200)
    ///     .background(ImageBackground::Transparent)
    ///     .antialiasing(Antialiasing::supersampling(2)?);
    /// scene.save_image("figure.png", &options)?;
    /// let png = scene.to_png(&options)?;
    /// scene.save_image("default.png", None)?;
    /// # Ok(()) }
    /// ```
    pub fn save_image<'a>(
        &self,
        path: impl AsRef<std::path::Path>,
        options: impl Into<Option<&'a ImageOptions>>,
    ) -> Result<(), String> {
        let options = options.into().cloned().unwrap_or_default();
        ImageRenderer::render_options(self, &options)?
            .save(path)
            .map_err(|e| e.to_string())
    }
    /// Encode the same final image as PNG bytes, without writing a file.
    pub fn to_png<'a>(
        &self,
        options: impl Into<Option<&'a ImageOptions>>,
    ) -> Result<Vec<u8>, String> {
        let options = options.into().cloned().unwrap_or_default();
        let image = ImageRenderer::render_options(self, &options)?;
        let mut bytes = std::io::Cursor::new(Vec::new());
        image
            .write_to(&mut bytes, image::ImageFormat::Png)
            .map_err(|e| e.to_string())?;
        Ok(bytes.into_inner())
    }
}
