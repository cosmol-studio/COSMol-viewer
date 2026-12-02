use glam::{Mat4, Vec3, Vec4};
use serde::{Deserialize, Serialize};

use crate::display::Display;
use crate::scene::Silhouettes;
use crate::shapes::{Sphere, SphereInstance, Stick, StickInstance};

pub trait Logger: Send + Sync + Copy {
    fn log(&self, message: impl std::fmt::Display);
    fn error(&self, message: impl std::fmt::Display);
    fn warn(&self, message: impl std::fmt::Display);
}

#[derive(Clone, Copy)]
pub struct RustLogger;

impl Logger for RustLogger {
    fn log(&self, message: impl std::fmt::Display) {
        println!("[LOG] {}", message);
    }
    fn warn(&self, message: impl std::fmt::Display) {
        eprintln!("[WARN] {}", message);
    }
    fn error(&self, message: impl std::fmt::Display) {
        eprintln!("[ERROR] {}", message);
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy)]
pub struct Material {
    pub color: Option<Vec3>,
    pub opacity: f32,
    pub visible: bool,
    pub roughness: f32,
    pub metallic: f32,
    pub wireframe: bool,
}

impl Default for Material {
    fn default() -> Self {
        Self {
            color: None,
            opacity: 1.0,
            visible: true,
            roughness: 0.65,
            metallic: 0.0,
            wireframe: false,
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, Default, Copy)]
pub struct Interaction {
    pub clickable: bool,
    pub hoverable: bool,
    pub context_menu_enabled: bool,
    // 可扩展为事件 enum，如 Click(EventCallback)
}

pub trait Interpolatable {
    /// t ∈ [0.0, 1.0]，返回两个实例之间的插值
    fn interpolate(&self, other: &Self, t: f32, logger: impl Logger) -> Self;
}

// -------------------- 图元结构体 --------------------------
#[derive(Serialize, Deserialize, Debug, Clone)]
pub enum Shape {
    Sphere(Sphere),
    Stick(Stick),
    Display(Display),
    Qudrate,
    Silhouetted(Box<Shape>, Silhouettes),
}

impl Shape {
    pub(crate) fn append_instances(&self, scale: f32, groups: &mut InstanceGroups) {
        match self.geometry() {
            Self::Sphere(sphere) => groups.spheres.push(sphere.to_instance(scale)),
            Self::Display(display) => display.append_instances(scale, groups),
            _ => {}
        }
    }

    pub(crate) fn render_mesh(&self, scale: f32) -> (std::borrow::Cow<'_, MeshData>, f32) {
        match self.geometry() {
            Self::Display(display) => (std::borrow::Cow::Borrowed(&display.mesh), scale),
            shape => (std::borrow::Cow::Owned(shape.to_mesh(scale)), 1.0),
        }
    }

    pub fn with_silhouettes(self, settings: Silhouettes) -> Self {
        match self {
            Self::Silhouetted(shape, _) => Self::Silhouetted(shape, settings),
            shape => Self::Silhouetted(Box::new(shape), settings),
        }
    }

    pub(crate) fn geometry(&self) -> &Self {
        match self {
            Self::Silhouetted(shape, _) => shape.geometry(),
            shape => shape,
        }
    }

    pub(crate) fn geometry_mut(&mut self) -> &mut Self {
        match self {
            Self::Silhouetted(shape, _) => shape.geometry_mut(),
            shape => shape,
        }
    }

    pub(crate) fn silhouette_settings(&self) -> Option<Silhouettes> {
        match self {
            Self::Silhouetted(_, settings) => Some(*settings),
            Self::Display(display) => display.instances.legacy_silhouettes(),
            _ => None,
        }
        .filter(|settings| settings.validate_shape().is_ok())
    }
}

#[derive(Debug, Clone, Copy, Hash, PartialEq, Eq)]
pub enum ShapeKind {
    Sphere,
    Stick,
}

pub struct InstanceData {
    pub position: [f32; 3],
    pub scale: f32, // 比如 Sphere 半径或 Cylinder 长度
    pub color: [f32; 4],
    pub extra: Option<[f32; 3]>, // 比如 Cylinder 要方向向量
}

impl Interpolatable for Shape {
    fn interpolate(&self, other: &Self, t: f32, logger: impl Logger) -> Self {
        let geometry = match (self.geometry(), other.geometry()) {
            (Shape::Sphere(a), Shape::Sphere(b)) => Shape::Sphere(a.interpolate(b, t, logger)),
            (Shape::Stick(a), Shape::Stick(b)) => Shape::Stick(a.interpolate(b, t, logger)),
            (Shape::Display(a), Shape::Display(b)) => Shape::Display(a.interpolate(b, t, logger)),
            (first, _) => first.clone(),
        };
        match self {
            Self::Silhouetted(_, settings) => geometry.with_silhouettes(*settings),
            _ => geometry,
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, Default)]
pub struct InstanceGroups {
    pub spheres: Vec<SphereInstance>,
    pub sticks: Vec<StickInstance>,
    // Keep the published geometry layout readable by postcard and JSON.
    #[serde(default, rename = "outlines")]
    pub(crate) legacy_outlines: Vec<LegacyOutline>,
}

impl InstanceGroups {
    pub fn merge(&mut self, mut other: InstanceGroups) {
        self.spheres.append(&mut other.spheres);
        self.sticks.append(&mut other.sticks);
    }

    fn legacy_silhouettes(&self) -> Option<Silhouettes> {
        let settings = &self.legacy_outlines.first()?.settings;
        (settings.enabled && settings.width > 0.0).then_some(Silhouettes {
            color: settings.color,
            ..Silhouettes::default()
        })
    }
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub(crate) struct LegacyOutline {
    settings: LegacyOutlineSettings,
    spheres: Vec<SphereInstance>,
    sticks: Vec<StickInstance>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
struct LegacyOutlineSettings {
    enabled: bool,
    color: Vec3,
    width: f32,
}

impl IntoInstanceGroups for Shape {
    fn to_instance_group(&self, scale: f32) -> InstanceGroups {
        let mut groups = InstanceGroups::default();

        match self {
            Shape::Sphere(s) => {
                groups.spheres.push(s.to_instance(scale));
            }
            Shape::Display(display) => {
                return display.instances(scale);
            }
            Shape::Silhouetted(shape, _) => return shape.to_instance_group(scale),
            _ => {}
        }
        groups
    }
}

pub trait IntoInstanceGroups {
    fn to_instance_group(&self, scale: f32) -> InstanceGroups;
}

pub trait ToMesh {
    fn to_mesh(&self, scale: f32) -> MeshData;
}

impl ToMesh for Shape {
    fn to_mesh(&self, scale: f32) -> MeshData {
        match self {
            Shape::Sphere(s) => s.to_mesh(scale),
            Shape::Stick(s) => s.to_mesh(scale),
            Shape::Display(display) => display.mesh(scale),
            Shape::Silhouetted(shape, _) => shape.to_mesh(scale),
            Shape::Qudrate => todo!(),
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, Default)]
pub struct MeshData {
    pub vertices: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    pub indices: Vec<u32>,
    pub colors: Option<Vec<Vec4>>,
    pub material_params: Option<Vec<[f32; 2]>>,
    pub transform: Option<Mat4>, // 可选位移旋转缩放
    pub is_wireframe: bool,
}

impl MeshData {
    /// Append another MeshData into this one.
    pub fn append(&mut self, other: &MeshData) {
        let base = self.vertices.len() as u32;

        // append vertices
        self.vertices.extend(&other.vertices);

        // append normals
        self.normals.extend(&other.normals);

        // append colors
        if let Some(ref mut my_colors) = self.colors {
            if let Some(ref other_colors) = other.colors {
                my_colors.extend(other_colors);
            }
        } else if let Some(ref other_colors) = other.colors {
            self.colors = Some(other_colors.clone());
        }

        if let Some(ref mut my_params) = self.material_params {
            if let Some(ref other_params) = other.material_params {
                my_params.extend(other_params.iter().copied());
            }
        } else if let Some(ref other_params) = other.material_params {
            self.material_params = Some(other_params.clone());
        }

        // append indices with offset
        self.indices.extend(other.indices.iter().map(|i| i + base));
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Color(pub Vec3);

impl Color {
    pub fn from_hex(value: &str) -> Result<Self, &'static str> {
        let hex = value.strip_prefix('#').unwrap_or(value);
        if hex.len() != 6 || !hex.is_ascii() {
            return Err("Hex color must contain six ASCII hex digits");
        }
        let mut rgb = [0; 3];
        for (index, output) in rgb.iter_mut().enumerate() {
            *output = u8::from_str_radix(&hex[index * 2..index * 2 + 2], 16)
                .map_err(|_| "Invalid hex color")?;
        }
        Ok(Self::from(rgb))
    }
}

impl From<Vec3> for Color {
    fn from(c: Vec3) -> Self {
        Color(c)
    }
}

impl From<[u8; 3]> for Color {
    fn from(c: [u8; 3]) -> Self {
        Color(Vec3::new(
            c[0] as f32 / 255.0,
            c[1] as f32 / 255.0,
            c[2] as f32 / 255.0,
        ))
    }
}

impl From<&str> for Color {
    fn from(s: &str) -> Self {
        let s = s.trim_start_matches('#');

        assert!(s.len() == 6, "HEX color must be 6 characters");

        let r = u8::from_str_radix(&s[0..2], 16).unwrap();
        let g = u8::from_str_radix(&s[2..4], 16).unwrap();
        let b = u8::from_str_radix(&s[4..6], 16).unwrap();

        Color::from([r, g, b])
    }
}

impl Into<Vec3> for Color {
    fn into(self) -> Vec3 {
        self.0
    }
}

pub trait Stylable {
    fn style_mut(&mut self) -> &mut Material;
    fn color<C: Into<Color>>(mut self, color: C) -> Self
    where
        Self: Sized,
    {
        self.style_mut().color = Some(color.into().into());
        self
    }

    fn opacity(mut self, opacity: f32) -> Self
    where
        Self: Sized,
    {
        self.style_mut().opacity = opacity;
        self
    }

    fn roughness(mut self, roughness: f32) -> Self
    where
        Self: Sized,
    {
        if !(0.0..=1.0).contains(&roughness) {
            panic!("roughness must be between 0.0 and 1.0, got {}", roughness);
        }
        self.style_mut().roughness = roughness;
        self
    }
    fn metallic(mut self, metallic: f32) -> Self
    where
        Self: Sized,
    {
        if !(0.0..=1.0).contains(&metallic) {
            panic!("metallic must be between 0.0 and 1.0, got {}", metallic);
        }
        self.style_mut().metallic = metallic;
        self
    }
}

#[macro_export]
macro_rules! impl_stylable_methods {
    ($ty:ty, $style:ident) => {
        impl $ty {
            pub fn color<C: Into<$crate::utils::Color>>(mut self, color: C) -> Self {
                self.$style.color = Some(color.into().into());
                self
            }

            pub fn opacity(mut self, opacity: f32) -> Self {
                self.$style.opacity = opacity;
                self
            }

            pub fn roughness(mut self, roughness: f32) -> Self {
                if !(0.0..=1.0).contains(&roughness) {
                    panic!("roughness must be between 0.0 and 1.0, got {}", roughness);
                }
                self.$style.roughness = roughness;
                self
            }

            pub fn metallic(mut self, metallic: f32) -> Self {
                if !(0.0..=1.0).contains(&metallic) {
                    panic!("metallic must be between 0.0 and 1.0, got {}", metallic);
                }
                self.$style.metallic = metallic;
                self
            }
        }
    };
}

pub enum RenderQuality {
    Low,
    Medium,
    High,
    Ultra,
}
