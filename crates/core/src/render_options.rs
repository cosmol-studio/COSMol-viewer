//! Viewer quality settings, independent of scene content and output dimensions.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PostAntialiasing {
    #[default]
    None,
    Smaa,
}

/// Interactive scene quality. Defaults preserve the existing rendering path.
/// Scale multiplies each physical dimension after the display's DPR is applied.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RenderOptions {
    pub render_scale: f32,
    pub post_antialiasing: PostAntialiasing,
}

impl Default for RenderOptions {
    fn default() -> Self {
        Self {
            render_scale: 1.0,
            post_antialiasing: PostAntialiasing::None,
        }
    }
}

impl RenderOptions {
    pub fn validate(self) -> Result<(), String> {
        if !self.render_scale.is_finite() || !(1.0..=4.0).contains(&self.render_scale) {
            return Err("render_scale must be finite and between 1 and 4".into());
        }
        Ok(())
    }

    pub(crate) fn dimensions(self, size: [i32; 2], max_size: i32) -> Result<[i32; 2], String> {
        self.validate()?;
        let scaled = size.map(|v| (f64::from(v) * f64::from(self.render_scale)).ceil());
        if size.iter().any(|&v| v <= 0) || scaled.iter().any(|&v| v > f64::from(max_size)) {
            return Err(format!(
                "render_scale exceeds the GPU framebuffer limit ({max_size}px)"
            ));
        }
        let scaled = scaled.map(|v| v as i32);
        // Bound allocations before asking the driver for multiple color/depth buffers.
        if i64::from(scaled[0]) * i64::from(scaled[1]) > 32 * 1024 * 1024 {
            return Err("scaled viewport exceeds the 32-megapixel render budget".into());
        }
        Ok(scaled)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scale_validation_and_gpu_limits() {
        for render_scale in [0., 0.5, 4.1, f32::NAN, f32::INFINITY] {
            assert!(
                RenderOptions {
                    render_scale,
                    ..Default::default()
                }
                .validate()
                .is_err()
            );
        }
        let options = RenderOptions {
            render_scale: 1.5,
            ..Default::default()
        };
        assert_eq!(options.dimensions([641, 479], 4096).unwrap(), [962, 719]);
        assert!(options.dimensions([3000, 2000], 4096).is_err());
        assert!(
            RenderOptions::default()
                .dimensions([8192, 8192], 16384)
                .is_err()
        );
        assert_eq!(
            serde_json::from_str::<RenderOptions>("{}").unwrap(),
            RenderOptions::default()
        );
    }
}
