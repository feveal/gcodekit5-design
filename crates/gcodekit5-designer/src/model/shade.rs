//! Independent laser shade geometry and engraving settings.

use csgrs::sketch::Sketch;
use lyon::math::Transform;
use lyon::path::Path;
use serde::{Deserialize, Serialize};

use super::{DesignPath, DesignerShape, Point, Property, RasterImage};

/// A copied closed boundary with independent laser engraving settings.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesignShade {
    pub boundary: DesignPath,
    pub feed_rate: f64,
    pub travel_rate: f64,
    pub power_percent: f64,
    pub ppi: f64,
    pub scan_direction: String,
}

impl DesignShade {
    /// Creates a shade using the raster engraving defaults.
    pub fn new(boundary: DesignPath) -> Self {
        let defaults = RasterImage::default();
        Self {
            boundary,
            feed_rate: defaults.feed_rate,
            travel_rate: defaults.travel_rate,
            power_percent: defaults.max_power,
            ppi: defaults.ppi,
            scan_direction: defaults.scan_direction,
        }
    }
}

impl DesignerShape for DesignShade {
    fn render(&self) -> Path {
        self.boundary.render()
    }

    fn as_csg(&self) -> Sketch<()> {
        self.boundary.as_csg()
    }

    fn bounds(&self) -> (f64, f64, f64, f64) {
        self.boundary.bounds()
    }

    fn transform(&mut self, transform: &Transform) {
        self.boundary.transform(transform);
    }

    fn properties(&self) -> Vec<Property> {
        self.boundary.properties()
    }

    fn contains_point(&self, point: Point, tolerance: f64) -> bool {
        self.boundary.contains_point(point, tolerance)
    }

    fn resize(&mut self, handle: usize, dx: f64, dy: f64) {
        self.boundary.resize(handle, dx, dy);
    }
}
