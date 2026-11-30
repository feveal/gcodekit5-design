//! # Involute Gear Shape
//!
//! A parametric involute spur gear defined by module, tooth count,
//! and pressure angle. Generates accurate involute tooth profiles
//! for CNC cutting.

//! # Involute Gear Shape
//!
//! A parametric involute spur gear defined by module, tooth count,
//! and pressure angle. Generates accurate involute tooth profiles
//! for CNC cutting.

use lyon::math::{Transform, point};
use lyon::path::Path;
use serde::{Deserialize, Serialize};

use super::{DesignPath, DesignerShape, LaserParams, Point, Property, PropertyValue};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesignGear {
    pub center: Point,
    pub module: f64,
    pub teeth: usize,
    pub pressure_angle_deg: f64, // Cambiar nombre para claridad, almacenar en grados
    pub rotation: f64,
    pub hole_diameter: f64,
    pub laser_params: LaserParams,
    /// Reflected across the vertical axis through `center` (applied before
    /// `rotation`). Set by mirror operations so asymmetric profiles mirror exactly.
    #[serde(default)]
    pub mirrored: bool,
    /// `true` while the shape matches its standard dimensions; cleared when it is
    /// scaled by hand. Its parameters are kept so the standard shape can be restored.
    #[serde(default = "super::default_standard")]
    pub standard: bool,
    /// Uniform render scale about `center` (1.0 for a standard shape).
    #[serde(default = "super::default_scale")]
    pub scale: f64,
}

impl DesignGear {
    pub fn new(center: Point, module: f64, teeth: usize) -> Self {
        Self {
            center,
            module,
            teeth,
            pressure_angle_deg: 20.0, // Grados sexagesimales
            rotation: 0.0,
            hole_diameter: 10.0,
            laser_params: LaserParams::default(),
            mirrored: false,
            standard: true,
            scale: 1.0,
        }
    }
}

impl DesignerShape for DesignGear {
    fn render(&self) -> Path {
        // Pasar el ángulo en radianes o grados según espere generate_spur_gear
        // Probablemente espera radianes
        let path = crate::parametric_shapes::generate_spur_gear(
            self.center,
            self.module,
            self.teeth,
            self.pressure_angle_deg, // Convertir a radianes
            self.hole_diameter,
        );

        match super::parametric_render_transform(
            self.center,
            self.rotation,
            self.mirrored,
            self.scale,
        ) {
            Some(transform) => path.transformed(&transform),
            None => path,
        }
    }

    fn as_csg(&self) -> csgrs::sketch::Sketch<()> {
        let path = self.render();
        DesignPath::from_lyon_path(&path).as_csg()
    }

    fn bounds(&self) -> (f64, f64, f64, f64) {
        let path = self.render();
        let bb = lyon::algorithms::aabb::bounding_box(path.iter());
        (
            bb.min.x as f64,
            bb.min.y as f64,
            bb.max.x as f64,
            bb.max.y as f64,
        )
    }

    fn transform(&mut self, t: &Transform) {
        let p = t.transform_point(point(self.center.x as f32, self.center.y as f32));
        self.center = Point::new(p.x as f64, p.y as f64);

        let sx =
            super::apply_linear_transform_to_parametric(t, &mut self.rotation, &mut self.mirrored);
        super::scale_parametric(&mut self.scale, &mut self.standard, sx);
    }

    fn properties(&self) -> Vec<Property> {
        vec![
            Property {
                name: "Module".to_string(),
                value: PropertyValue::Number(self.module),
            },
            Property {
                name: "Teeth".to_string(),
                value: PropertyValue::Number(self.teeth as f64),
            },
            Property {
                name: "Pressure Angle".to_string(),
                value: PropertyValue::Number(self.pressure_angle_deg), // Ya en grados
            },
            Property {
                name: "Hole Diameter".to_string(),
                value: PropertyValue::Number(self.hole_diameter),
            },
            Property {
                name: "Center X".to_string(),
                value: PropertyValue::Number(self.center.x),
            },
            Property {
                name: "Center Y".to_string(),
                value: PropertyValue::Number(self.center.y),
            },
            Property {
                name: "Rotation".to_string(),
                value: PropertyValue::Number(self.rotation),
            },
        ]
    }

    fn contains_point(&self, p: Point, tolerance: f64) -> bool {
        let (x1, y1, x2, y2) = self.bounds();
        p.x >= x1 - tolerance
            && p.x <= x2 + tolerance
            && p.y >= y1 - tolerance
            && p.y <= y2 + tolerance
    }

    fn resize(&mut self, handle: usize, dx: f64, dy: f64) {
        if handle == 4 {
            self.translate(dx, dy);
        }
    }
}
