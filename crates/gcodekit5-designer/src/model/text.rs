//! # Text Shape
//!
//! A text design shape that renders glyphs as Lyon paths for CNC toolpath
//! generation. Uses the font manager for font loading and supports
//! bold, italic, font size, and letter spacing.

use lyon::math::{Transform, point};
use lyon::path::Path;
use serde::{Deserialize, Serialize};

use csgrs::sketch::Sketch;
use csgrs::traits::CSG;
use nalgebra::{Matrix4, Vector3};
use rusttype::{Scale, point as rt_point};

use super::{DesignerShape, LaserParams, Point, Property, PropertyValue};
use crate::font_manager;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesignText {
    pub text: String,
    pub x: f64,
    pub y: f64,
    pub font_size: f64,
    pub font_family: String,
    pub bold: bool,
    pub italic: bool,
    pub rotation: f64,
    pub laser_params: LaserParams,
}

impl DesignText {
    pub fn new(text: String, x: f64, y: f64, font_size: f64) -> Self {
        Self {
            text,
            x,
            y,
            font_size,
            font_family: "Sans".to_string(),
            bold: false,
            italic: false,
            rotation: 0.0,
            laser_params: LaserParams::default(),
        }
    }

    /// Calcula el bounding box del texto asumiendo que (x, y) es el CENTRO.
    fn calculate_bounds(&self) -> (f64, f64, f64, f64) {
        let font = font_manager::get_font_for(&self.font_family, self.bold, self.italic);
        let scale = Scale::uniform(self.font_size as f32);
        let v_metrics = font.v_metrics(scale);

        let start = rt_point(0.0, v_metrics.ascent);
        let glyphs: Vec<_> = font.layout(&self.text, scale, start).collect();

        if glyphs.is_empty() {
            let approx_width = self.text.len() as f64 * self.font_size * 0.6;
            let height = self.font_size;
            return (
                self.x - approx_width / 2.0,
                self.y - height / 2.0,
                self.x + approx_width / 2.0,
                self.y + height / 2.0,
            );
        }

        let mut min_x = f32::MAX;
        let mut min_y = f32::MAX;
        let mut max_x = f32::MIN;
        let mut max_y = f32::MIN;

        for glyph in &glyphs {
            if let Some(bb) = glyph.unpositioned().exact_bounding_box() {
                let pos = glyph.position();
                min_x = min_x.min(pos.x + bb.min.x);
                min_y = min_y.min(pos.y + bb.min.y);
                max_x = max_x.max(pos.x + bb.max.x);
                max_y = max_y.max(pos.y + bb.max.y);
            }
        }

        if !min_x.is_finite() || !max_x.is_finite() || !min_y.is_finite() || !max_y.is_finite() {
            let approx_width = self.text.len() as f64 * self.font_size * 0.6;
            let height = self.font_size;
            return (
                self.x - approx_width / 2.0,
                self.y - height / 2.0,
                self.x + approx_width / 2.0,
                self.y + height / 2.0,
            );
        }

        // Ancho y alto reales del bloque de glifos (rusttype, Y-down).
        let rel_width = (max_x - min_x) as f64;
        let rel_height = (max_y - min_y) as f64;

        // Centrar el AABB real en (self.x, self.y) en coords canvas (Y-up).
        // No importa dónde esté la baseline: el bloque de glifos (su AABB)
        // queda centrado en el punto que el usuario controla.
        let canvas_x_left = self.x - rel_width / 2.0;
        let canvas_y_bottom = self.y - rel_height / 2.0;

        (
            canvas_x_left,
            canvas_y_bottom,
            canvas_x_left + rel_width,
            canvas_y_bottom + rel_height,
        )
    }
}

/// Collects rusttype glyph outlines into a lyon path in canvas coordinates (Y-up).
struct GlyphPathBuilder {
    builder: lyon::path::path::Builder,
    offset_x: f32,
    baseline_y: f32,
    open: bool,
}

impl GlyphPathBuilder {
    fn map(&self, x: f32, y: f32) -> lyon::math::Point {
        point(self.offset_x + x, self.baseline_y - y)
    }

    fn end_open(&mut self, close: bool) {
        if self.open {
            self.builder.end(close);
            self.open = false;
        }
    }
}

impl rusttype::OutlineBuilder for GlyphPathBuilder {
    fn move_to(&mut self, x: f32, y: f32) {
        self.end_open(false);
        self.builder.begin(self.map(x, y));
        self.open = true;
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.builder.line_to(self.map(x, y));
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.builder
            .quadratic_bezier_to(self.map(x1, y1), self.map(x, y));
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.builder
            .cubic_bezier_to(self.map(x1, y1), self.map(x2, y2), self.map(x, y));
    }

    fn close(&mut self) {
        self.end_open(true);
    }
}

impl DesignText {
    /// Returns the glyph contours of the text as a lyon path, using the same layout
    /// as toolpath generation (left/bottom of the bounds, baseline offset by the line
    /// gap, kerning, multi-line) and applying the shape rotation about the bounds centre.
    pub fn outline_path(&self) -> Path {
        let font = font_manager::get_font_for(&self.font_family, self.bold, self.italic);
        let scale = Scale::uniform(self.font_size as f32);
        let v_metrics = font.v_metrics(scale);
        let line_height = v_metrics.ascent - v_metrics.descent - v_metrics.line_gap;

        let (left, bottom, right, top) = self.calculate_bounds();
        let mut baseline_y = bottom as f32 + v_metrics.line_gap;
        let mut caret_x = left as f32;
        let mut prev = None;

        let mut glyph_builder = GlyphPathBuilder {
            builder: Path::builder(),
            offset_x: 0.0,
            baseline_y: 0.0,
            open: false,
        };

        for ch in self.text.chars() {
            if ch == '\n' {
                caret_x = left as f32;
                baseline_y -= line_height;
                prev = None;
                continue;
            }

            let base = font.glyph(ch);
            let base_id = base.id();
            if let Some(prev_id) = prev {
                caret_x += font.pair_kerning(scale, prev_id, base_id);
            }
            let scaled = base.scaled(scale);
            let advance = scaled.h_metrics().advance_width;

            if ch != ' ' {
                glyph_builder.offset_x = caret_x;
                glyph_builder.baseline_y = baseline_y;
                scaled.build_outline(&mut glyph_builder);
                glyph_builder.end_open(true);
            }

            caret_x += advance;
            prev = Some(base_id);
        }

        let path = glyph_builder.builder.build();
        if self.rotation.abs() > 1e-6 {
            let cx = ((left + right) / 2.0) as f32;
            let cy = ((bottom + top) / 2.0) as f32;
            let transform = Transform::translation(-cx, -cy)
                .then_rotate(lyon::math::Angle::radians(
                    (-self.rotation).to_radians() as f32
                ))
                .then_translate(lyon::math::vector(cx, cy));
            return path.transformed(&transform);
        }
        path
    }
}

impl DesignerShape for DesignText {
    fn render(&self) -> Path {
        let (x1, y1, x2, y2) = self.calculate_bounds();

        let mut builder = Path::builder();
        builder.add_rectangle(
            &lyon::math::Box2D::new(point(x1 as f32, y1 as f32), point(x2 as f32, y2 as f32)),
            lyon::path::Winding::Positive,
        );
        let path = builder.build();

        if self.rotation.abs() > 1e-6 {
            let cx = (x1 + x2) / 2.0;
            let cy = (y1 + y2) / 2.0;
            let transform = Transform::translation(-cx as f32, -cy as f32)
                .then_rotate(lyon::math::Angle::radians(self.rotation.to_radians() as f32))
                .then_translate(lyon::math::vector(cx as f32, cy as f32));
            return path.transformed(&transform);
        }
        path
    }

    fn as_csg(&self) -> Sketch<()> {
        let (x1, y1, x2, y2) = self.calculate_bounds();
        let w = x2 - x1;
        let h = y2 - y1;
        let sketch = Sketch::rectangle(w, h, None);
        let cx = x1 + w / 2.0;
        let cy = y1 + h / 2.0;

        let center_fix = Matrix4::new_translation(&Vector3::new(-w / 2.0, -h / 2.0, 0.0));
        let rotation = Matrix4::new_rotation(Vector3::new(0.0, 0.0, self.rotation.to_radians()));
        let translation = Matrix4::new_translation(&Vector3::new(cx, cy, 0.0));

        sketch.transform(&(translation * rotation * center_fix))
    }

    fn bounds(&self) -> (f64, f64, f64, f64) {
        self.calculate_bounds()
    }

    fn transform(&mut self, t: &Transform) {
        let p = t.transform_point(point(self.x as f32, self.y as f32));
        self.x = p.x as f64;
        self.y = p.y as f64;

        let sx = (t.m11 * t.m11 + t.m12 * t.m12).sqrt();
        let sy = (t.m21 * t.m21 + t.m22 * t.m22).sqrt();
        let s = ((sx + sy) / 2.0).max(1e-6);
        self.font_size *= s as f64;

        let angle_deg = t.m12.atan2(t.m11).to_degrees() as f64;
        let det = t.m11 * t.m22 - t.m12 * t.m21;
        let mut new_rotation = self.rotation + angle_deg;
        if det < 0.0 {
            new_rotation = -new_rotation;
        }
        self.rotation = new_rotation;
    }

    fn properties(&self) -> Vec<Property> {
        vec![
            Property {
                name: "Text".to_string(),
                value: PropertyValue::String(self.text.clone()),
            },
            Property {
                name: "X".to_string(),
                value: PropertyValue::Number(self.x),
            },
            Property {
                name: "Y".to_string(),
                value: PropertyValue::Number(self.y),
            },
            Property {
                name: "Font Size".to_string(),
                value: PropertyValue::Number(self.font_size),
            },
            Property {
                name: "Rotation".to_string(),
                value: PropertyValue::Number(self.rotation),
            },
        ]
    }

    fn contains_point(&self, p: Point, tolerance: f64) -> bool {
        let (x1, y1, x2, y2) = self.calculate_bounds();
        p.x >= x1 - tolerance
            && p.x <= x2 + tolerance
            && p.y >= y1 - tolerance
            && p.y <= y2 + tolerance
    }

    fn resize(&mut self, handle: usize, dx: f64, dy: f64) {
        if handle == 4 {
            self.translate(dx, dy);
            return;
        }

        let (x1, y1, x2, y2) = self.calculate_bounds();
        let current_width = x2 - x1;
        let current_height = y2 - y1;

        let new_width = (current_width + dx).max(10.0);
        let new_height = (current_height + dy).max(10.0);

        let scale_x = new_width / current_width;
        let scale_y = new_height / current_height;
        let scale = (scale_x + scale_y) / 2.0;

        self.font_size = (self.font_size * scale).max(4.0);
    }

    fn translate(&mut self, dx: f64, dy: f64) {
        self.x += dx;
        self.y += dy;
    }
}
