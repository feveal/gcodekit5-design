//! Image Engraving Tool - Generates continuous G-code for laser engraving

use super::shade_engraver::{Ring, scan_spans};
use crate::gcode_gen::MachineLimits;
use crate::model::{DesignerShape, Shape};
use anyhow::{Context, Result, bail};
use image::{DynamicImage, GrayImage};
use std::path::Path;

/// Rotation angles
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RotationAngle {
    Degrees0,
    Degrees90,
    Degrees180,
    Degrees270,
}

/// Scanning direction
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ScanDirection {
    Horizontal,
    Vertical,
}

/// Halftoning method: how grey levels become on/off laser dots.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HalftoneMethod {
    /// Grey levels are engraved as laser power (no halftoning).
    #[default]
    None,
    /// Pixels at or above the threshold are white, the rest black.
    Threshold,
    /// Ordered dithering with a 4x4 Bayer matrix.
    Bayer4x4,
    /// Floyd-Steinberg error diffusion.
    FloydSteinberg,
    /// Atkinson error diffusion.
    Atkinson,
}

impl HalftoneMethod {
    /// The method for a raster image's `dithering` name (`"none"`,
    /// `"threshold"`, `"floyd"`, `"atkinson"`, `"bayer"`); unknown names are
    /// treated as `None`.
    pub fn from_name(name: &str) -> Self {
        match name {
            "threshold" => Self::Threshold,
            "bayer" => Self::Bayer4x4,
            "floyd" => Self::FloydSteinberg,
            "atkinson" => Self::Atkinson,
            _ => Self::None,
        }
    }
}

/// Structure containing the engraving parameters
#[derive(Debug, Clone)]
pub struct EngravingParams {
    pub width_mm: f32,
    pub height_mm: Option<f32>,
    pub feed_rate: f32,
    pub travel_rate: f32,
    pub min_power: f32,
    pub max_power: f32,
    pub ppi: f32,
    pub scan_direction: ScanDirection,
    pub bidirectional: bool,
    pub invert: bool,
    pub mirror_x: bool,
    pub mirror_y: bool,
    pub rotation: RotationAngle,
    /// Halftoning applied after scaling (and inversion).
    pub halftone: HalftoneMethod,
    /// Cut-off for [`HalftoneMethod::Threshold`] (0-255).
    pub halftone_threshold: u8,
    pub offset_x: f32,
    pub offset_y: f32,
    pub power_scale: f32,
    pub line_spacing: f32,
}

impl Default for EngravingParams {
    fn default() -> Self {
        Self {
            width_mm: 100.0,
            height_mm: None,
            feed_rate: 1000.0,
            travel_rate: 3000.0,
            min_power: 0.0,
            max_power: 100.0,
            ppi: 254.0,
            scan_direction: ScanDirection::Horizontal,
            bidirectional: true,
            invert: false,
            mirror_x: false,
            mirror_y: false,
            rotation: RotationAngle::Degrees0,
            halftone: HalftoneMethod::None,
            halftone_threshold: 127,
            offset_x: 10.0,
            offset_y: 10.0,
            power_scale: 1000.0,
            line_spacing: 1.0,
        }
    }
}

pub const OVERSCAN_MM: f32 = 2.5;

impl EngravingParams {
    /// Convert PPI to pixels per mm
    pub fn pixels_per_mm(&self) -> f32 {
        self.ppi / 25.4
    }
}

/// G-code generator for images
pub struct ImageEngraver {
    image: GrayImage,
    params: EngravingParams,
    mask: Option<ImageMask>,
    #[allow(dead_code)]
    output_width: u32,
    #[allow(dead_code)]
    output_height: u32,
}

enum ImageMask {
    Circle {
        x: f64,
        y: f64,
        radius: f64,
    },
    Ellipse {
        x: f64,
        y: f64,
        x_variance: f64,
        y_variance: f64,
        covariance: f64,
        radius_product: f64,
    },
    Rings(Vec<Ring>),
}

impl ImageEngraver {
    /// Check if a horizontal line (row) has any pixel that will produce laser power
    fn is_row_empty(&self, y: u32) -> bool {
        (0..self.image.width()).all(|x| {
            let intensity = self.image.get_pixel(x, y).0[0];
            let power = self.intensity_to_power(intensity);
            power == 0
        })
    }

    /// Get only rows that have content to engrave (actual laser power > 0)
    fn get_non_empty_rows(&self) -> Vec<u32> {
        let rows: Vec<u32> = (0..self.image.height())
            .rev()
            .filter(|&y| {
                let is_empty = self.is_row_empty(y);

                !is_empty
            })
            .collect();
        rows
    }

    fn get_non_empty_columns(&self) -> Vec<u32> {
        (0..self.image.width())
            .rev() // <- Añade esto para invertir el orden (derecha a izquierda)
            .filter(|&x| !self.is_column_empty(x))
            .collect()
    }

    fn is_column_empty(&self, x: u32) -> bool {
        (0..self.image.height()).all(|y| {
            let intensity = self.image.get_pixel(x, y).0[0];
            let power = self.intensity_to_power(intensity);
            power == 0
        })
    }

    /// Create a new engraver from a file
    pub fn from_file<P: AsRef<Path>>(path: P, params: EngravingParams) -> Result<Self> {
        let img = image::open(path.as_ref()).context("Failed to load image file")?;
        Self::from_image(img, params)
    }

    /// Create a new engraver from a designer RasterImage
    pub fn from_raster_image(
        image: &crate::model::RasterImage,
        params: EngravingParams,
    ) -> Result<Self> {
        let path = image
            .original_path
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("Image has no original path"))?;

        let img = image::open(path).context("Failed to load image file")?;
        Self::from_image(img, params)
    }

    pub fn from_image(img: DynamicImage, params: EngravingParams) -> Result<Self> {
        // Componer sobre fondo blanco si la imagen tiene canal alfa
        let img = if img.color().has_alpha() {
            // Componer la imagen original sobre fondo blanco
            let mut composed = img.to_rgba8();
            for pixel in composed.pixels_mut() {
                let alpha = pixel[3] as f32 / 255.0;
                if alpha < 1.0 {
                    // Mezclar con blanco (255,255,255)
                    pixel[0] = ((pixel[0] as f32 * alpha) + (255.0 * (1.0 - alpha))) as u8;
                    pixel[1] = ((pixel[1] as f32 * alpha) + (255.0 * (1.0 - alpha))) as u8;
                    pixel[2] = ((pixel[2] as f32 * alpha) + (255.0 * (1.0 - alpha))) as u8;
                }
                pixel[3] = 255; // Canal alfa opaco después de componer
            }
            DynamicImage::ImageRgba8(composed)
        } else {
            img
        };

        let mut gray = img.to_luma8();

        // Aplicar transformaciones
        if params.mirror_x {
            image::imageops::flip_horizontal_in_place(&mut gray);
        }
        if params.mirror_y {
            image::imageops::flip_vertical_in_place(&mut gray);
        }

        if params.rotation != RotationAngle::Degrees0 {
            gray = match params.rotation {
                RotationAngle::Degrees90 => image::imageops::rotate90(&gray),
                RotationAngle::Degrees180 => image::imageops::rotate180(&gray),
                RotationAngle::Degrees270 => image::imageops::rotate270(&gray),
                RotationAngle::Degrees0 => gray,
            };
        }

        let width = gray.width();
        let height = gray.height();
        let output_width = (params.width_mm * params.pixels_per_mm()) as u32;
        let aspect_ratio = height as f32 / width as f32;
        let output_height = params
            .height_mm
            .map(|h| (h * params.pixels_per_mm()) as u32)
            .unwrap_or((output_width as f32 * aspect_ratio) as u32);

        gray = image::imageops::resize(
            &gray,
            output_width,
            output_height,
            image::imageops::FilterType::Lanczos3,
        );

        if params.invert {
            image::imageops::invert(&mut gray);
        }
        Self::apply_halftoning(&mut gray, &params);
        Ok(Self {
            image: gray,
            params,
            mask: None,
            output_width,
            output_height,
        })
    }

    /// Restricts engraving to a closed mask in design coordinates.
    ///
    /// # Arguments
    /// * `boundary` - The effective shape used by the canvas preview.
    ///
    /// # Returns
    /// The engraver with a mask, or an error if its geometry is invalid.
    pub fn with_mask(mut self, boundary: &Shape) -> Result<Self> {
        self.mask = Some(Self::mask_geometry(boundary)?);
        Ok(self)
    }

    /// Validates the closed geometry used as an image mask.
    ///
    /// # Arguments
    /// * `boundary` - The effective shape used by the canvas preview.
    ///
    /// # Returns
    /// An error if the boundary cannot be used for engraving.
    pub fn validate_mask(boundary: &Shape) -> Result<()> {
        Self::mask_geometry(boundary).map(|_| ())
    }

    fn mask_geometry(boundary: &Shape) -> Result<ImageMask> {
        let (cx, cy, angle) = match boundary {
            Shape::Path(path) => {
                let (x1, y1, x2, y2) = path.bounds();
                ((x1 + x2) / 2.0, (y1 + y2) / 2.0, path.rotation)
            }
            Shape::Circle(circle) => {
                if !circle.center.x.is_finite()
                    || !circle.center.y.is_finite()
                    || !circle.radius.is_finite()
                    || circle.radius <= 0.0
                {
                    bail!("Image mask circle has invalid geometry");
                }
                return Ok(ImageMask::Circle {
                    x: circle.center.x,
                    y: circle.center.y,
                    radius: circle.radius,
                });
            }
            Shape::Ellipse(ellipse) => {
                if !ellipse.center.x.is_finite()
                    || !ellipse.center.y.is_finite()
                    || !ellipse.rx.is_finite()
                    || !ellipse.ry.is_finite()
                    || !ellipse.rotation.is_finite()
                    || ellipse.rx <= 0.0
                    || ellipse.ry <= 0.0
                {
                    bail!("Image mask ellipse has invalid geometry");
                }
                let (sin, cos) = ellipse.rotation.to_radians().sin_cos();
                let rx2 = ellipse.rx * ellipse.rx;
                let ry2 = ellipse.ry * ellipse.ry;
                let x_variance = rx2 * cos * cos + ry2 * sin * sin;
                let y_variance = rx2 * sin * sin + ry2 * cos * cos;
                let covariance = (rx2 - ry2) * sin * cos;
                let radius_product = ellipse.rx * ellipse.ry;
                if !x_variance.is_finite()
                    || !y_variance.is_finite()
                    || !covariance.is_finite()
                    || !radius_product.is_finite()
                    || x_variance <= 0.0
                    || y_variance <= 0.0
                    || radius_product <= 0.0
                {
                    bail!("Image mask ellipse has invalid geometry");
                }
                return Ok(ImageMask::Ellipse {
                    x: ellipse.center.x,
                    y: ellipse.center.y,
                    x_variance,
                    y_variance,
                    covariance,
                    radius_product,
                });
            }
            Shape::Rectangle(rect) => {
                if !rect.center.x.is_finite()
                    || !rect.center.y.is_finite()
                    || !rect.width.is_finite()
                    || !rect.height.is_finite()
                    || !rect.rotation.is_finite()
                    || !rect.corner_radius.is_finite()
                    || rect.width <= 0.0
                    || rect.height <= 0.0
                {
                    bail!("Image mask rectangle has invalid geometry");
                }
                (0.0, 0.0, 0.0)
            }
            Shape::Triangle(triangle) => {
                if !triangle.center.x.is_finite()
                    || !triangle.center.y.is_finite()
                    || !triangle.width.is_finite()
                    || !triangle.height.is_finite()
                    || !triangle.rotation.is_finite()
                    || triangle.width <= 0.0
                    || triangle.height <= 0.0
                    || triangle.right_angle_corner > 3
                {
                    bail!("Image mask triangle has invalid geometry");
                }
                (0.0, 0.0, 0.0)
            }
            Shape::Polygon(_) => (0.0, 0.0, 0.0),
            _ => bail!("Unsupported image mask boundary"),
        };
        let (sin, cos) = angle.to_radians().sin_cos();
        let place = |p: lyon::math::Point| {
            let (dx, dy) = (p.x as f64 - cx, p.y as f64 - cy);
            (cx + dx * cos - dy * sin, cy + dx * sin + dy * cos)
        };
        let mut rings: Vec<Ring> = Vec::new();
        for event in boundary.render().iter() {
            match event {
                lyon::path::Event::Begin { at } => rings.push(vec![place(at)]),
                lyon::path::Event::Line { to, .. } => {
                    if let Some(ring) = rings.last_mut() {
                        ring.push(place(to));
                    }
                }
                lyon::path::Event::End { close: true, .. } => {}
                lyon::path::Event::End { close: false, .. } => bail!("Image mask is open"),
                lyon::path::Event::Quadratic { .. } | lyon::path::Event::Cubic { .. } => {
                    bail!("Curved modified image masks are not supported for engraving")
                }
            }
        }
        if rings.is_empty()
            || rings.iter().any(|ring| {
                ring.len() < 3 || ring.iter().any(|(x, y)| !x.is_finite() || !y.is_finite())
            })
        {
            bail!("Image mask has invalid geometry");
        }
        Ok(ImageMask::Rings(rings))
    }

    /// Get the output dimensions in millimeters
    pub fn output_size_mm(&self) -> (f32, f32) {
        (
            self.output_width as f32 / self.params.pixels_per_mm(),
            self.output_height as f32 / self.params.pixels_per_mm(),
        )
    }
    /// Turns the grey image into on/off dots with `params.halftone`.
    fn apply_halftoning(image: &mut GrayImage, params: &EngravingParams) {
        match params.halftone {
            HalftoneMethod::Threshold => Self::threshold(image, params.halftone_threshold),
            HalftoneMethod::Bayer4x4 => Self::bayer_dither(image),
            HalftoneMethod::FloydSteinberg => Self::floyd_steinberg(image),
            HalftoneMethod::Atkinson => Self::atkinson(image),
            HalftoneMethod::None => {}
        }
    }

    fn threshold(image: &mut GrayImage, threshold: u8) {
        for pixel in image.pixels_mut() {
            pixel.0[0] = if pixel.0[0] >= threshold { 255 } else { 0 };
        }
    }

    fn bayer_dither(image: &mut GrayImage) {
        let bayer = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];
        for y in 0..image.height() {
            for x in 0..image.width() {
                let val = image.get_pixel(x, y).0[0];
                let threshold = (bayer[(y % 4) as usize][(x % 4) as usize] * 16 + 8) as u8;
                image.put_pixel(x, y, image::Luma([if val >= threshold { 255 } else { 0 }]));
            }
        }
    }

    fn floyd_steinberg(image: &mut GrayImage) {
        let width = image.width();
        let height = image.height();
        let mut buffer: Vec<i16> = image.as_raw().iter().map(|&p| p as i16).collect();

        for y in 0..height {
            for x in 0..width {
                let idx = (y * width + x) as usize;
                let old = buffer[idx];
                let new = if old > 127 { 255 } else { 0 };
                buffer[idx] = new;
                let err = old - new;

                if x + 1 < width {
                    buffer[(y * width + x + 1) as usize] += err * 7 / 16;
                }
                if x > 0 && y + 1 < height {
                    buffer[((y + 1) * width + x - 1) as usize] += err * 3 / 16;
                }
                if y + 1 < height {
                    buffer[((y + 1) * width + x) as usize] += err * 5 / 16;
                }
                if x + 1 < width && y + 1 < height {
                    buffer[((y + 1) * width + x + 1) as usize] += err / 16;
                }
            }
        }

        for (i, &val) in buffer.iter().enumerate() {
            let x = (i as u32) % width;
            let y = (i as u32) / width;
            image.put_pixel(x, y, image::Luma([val.clamp(0, 255) as u8]));
        }
    }

    fn atkinson(image: &mut GrayImage) {
        let width = image.width();
        let height = image.height();
        let mut buffer: Vec<i16> = image.as_raw().iter().map(|&p| p as i16).collect();

        for y in 0..height {
            for x in 0..width {
                let idx = (y * width + x) as usize;
                let old = buffer[idx];
                let new = if old > 127 { 255 } else { 0 };
                buffer[idx] = new;
                let err = old - new;

                let neighbors = [(1, 0), (2, 0), (-1, 1), (0, 1), (1, 1), (0, 2)];
                for (dx, dy) in neighbors {
                    let nx = x as isize + dx;
                    let ny = y as isize + dy;
                    if nx >= 0 && nx < width as isize && ny >= 0 && ny < height as isize {
                        buffer[(ny as u32 * width + nx as u32) as usize] += err / 8;
                    }
                }
            }
        }

        for (i, &val) in buffer.iter().enumerate() {
            let x = (i as u32) % width;
            let y = (i as u32) / width;
            image.put_pixel(x, y, image::Luma([val.clamp(0, 255) as u8]));
        }
    }

    fn intensity_to_power(&self, intensity: u8) -> u32 {
        // A halftoned off dot is laser off, not Min Power.
        if intensity == 0 && self.params.halftone != HalftoneMethod::None {
            return 0;
        }
        let normalized = intensity as f32 / 255.0;
        let gamma = 0.7;
        let corrected = normalized.powf(gamma);
        let power =
            self.params.min_power + (corrected * (self.params.max_power - self.params.min_power));
        let raw_power = ((power * self.params.power_scale / 100.0) as u32).clamp(0, 1000);
        self.quantize_power(raw_power)
    }

    fn quantize_power(&self, power: u32) -> u32 {
        // Halftoned images are already on/off: keep full and zero power.
        if self.params.halftone != HalftoneMethod::None {
            return power;
        }
        // Reduce command churn by quantizing grayscale power levels.
        // This keeps tonal shading while avoiding one-pixel power changes.
        const LEVELS: u32 = 64;
        let step = (1000 + LEVELS / 2) / LEVELS; // ~16
        let quantized = ((power + step / 2) / step) * step;
        quantized.min(1000)
    }

    /// Generate G-code
    pub fn generate_gcode(&self) -> Result<String> {
        if let Some(mask) = &self.mask {
            return self
                .generate_masked_gcode(mask, None)
                .map(|(gcode, _)| gcode);
        }
        let mut gcode = String::new();

        gcode.push_str("; GcodeKit5 Image Engraving\n");
        gcode.push_str(&format!("; Feed Rate: {} \n", self.params.feed_rate,));
        gcode.push_str(&format!("; Max Power: {}% \n", self.params.max_power,));
        gcode.push_str("G90 G17 G40 G21\n"); // Absolute coordinates, XY Plane, Radius compensation off, Units mm, absolute coordinates

        let start_offset_x = self.params.offset_x.max(OVERSCAN_MM);
        let start_offset_y = self.params.offset_y.max(OVERSCAN_MM);

        gcode.push_str("M5\n");
        gcode.push_str(&format!(
            "G0 X{:.2} Y{:.2}\n",
            start_offset_x, start_offset_y
        ));
        gcode.push_str(&format!("F{:.0}\n", self.params.feed_rate));
        gcode.push('\n');

        let pixel_width = 1.0 / self.params.pixels_per_mm();
        let line_spacing = pixel_width;

        match self.params.scan_direction {
            ScanDirection::Horizontal => {
                self.generate_horizontal(&mut gcode, pixel_width, line_spacing)?;
            }
            ScanDirection::Vertical => {
                self.generate_vertical(&mut gcode, pixel_width, line_spacing)?;
            }
        }

        gcode.push_str("\nM5\n");
        gcode.push_str("G0 X0 Y0\n");

        Ok(gcode)
    }

    pub(crate) fn generate_gcode_with_limits(
        &self,
        limits: Option<&MachineLimits>,
    ) -> Result<(String, bool)> {
        match &self.mask {
            Some(mask) => self.generate_masked_gcode(mask, limits),
            None => self.generate_gcode().map(|gcode| (gcode, false)),
        }
    }

    fn generate_masked_gcode(
        &self,
        mask: &ImageMask,
        limits: Option<&MachineLimits>,
    ) -> Result<(String, bool)> {
        let pixel_spacing = 25.4 / f64::from(self.params.ppi);
        if !pixel_spacing.is_finite() || pixel_spacing <= 0.0 {
            bail!("Image engraving resolution must be positive");
        }
        let x_spacing = f64::from(self.params.width_mm) / f64::from(self.image.width());
        let y_spacing = self.params.height_mm.map_or(pixel_spacing, |height| {
            f64::from(height) / f64::from(self.image.height())
        });
        if !x_spacing.is_finite() || !y_spacing.is_finite() || x_spacing <= 0.0 || y_spacing <= 0.0
        {
            bail!("Image engraving dimensions must be positive");
        }
        let vertical = self.params.scan_direction == ScanDirection::Vertical;
        let rings: Vec<Ring> = match mask {
            ImageMask::Circle { .. } | ImageMask::Ellipse { .. } => Vec::new(),
            ImageMask::Rings(rings) => rings
                .iter()
                .map(|ring| {
                    ring.iter()
                        .map(|&(x, y)| if vertical { (y, x) } else { (x, y) })
                        .collect()
                })
                .collect(),
        };
        let (along_offset, across_offset, along_count, across_count, along_spacing, across_spacing) =
            if vertical {
                (
                    f64::from(self.params.offset_y),
                    f64::from(self.params.offset_x),
                    self.image.height(),
                    self.image.width(),
                    y_spacing,
                    x_spacing,
                )
            } else {
                (
                    f64::from(self.params.offset_x),
                    f64::from(self.params.offset_y),
                    self.image.width(),
                    self.image.height(),
                    x_spacing,
                    y_spacing,
                )
            };
        if !along_offset.is_finite() || !across_offset.is_finite() {
            bail!("Image engraving position must be finite");
        }

        let mut gcode = format!(
            "; GcodeKit5 Image Engraving\n; Feed Rate: {} \n; Max Power: {}% \nG90 G17 G40 G21\nM5\n",
            self.params.feed_rate, self.params.max_power
        );
        let along_word = if vertical { 'Y' } else { 'X' };
        let across_word = if vertical { 'X' } else { 'Y' };
        let mut forward = !vertical;
        let mut has_content = false;
        let mut outside_limits = false;
        for scan_index in (0..across_count).rev() {
            let across_index = if vertical {
                scan_index
            } else {
                across_count - 1 - scan_index
            };
            let across = ((across_offset + f64::from(across_index) * across_spacing) * 100.0)
                .round()
                / 100.0;
            let spans = match mask {
                ImageMask::Circle { x, y, radius } => {
                    let (along_center, across_center) = if vertical { (*y, *x) } else { (*x, *y) };
                    let delta = across - across_center;
                    if delta.abs() < *radius {
                        let half_span = (radius * radius - delta * delta).sqrt();
                        vec![(along_center - half_span, along_center + half_span)]
                    } else {
                        Vec::new()
                    }
                }
                ImageMask::Ellipse {
                    x,
                    y,
                    x_variance,
                    y_variance,
                    covariance,
                    radius_product,
                } => {
                    let (along_center, across_center, across_variance) = if vertical {
                        (*y, *x, *x_variance)
                    } else {
                        (*x, *y, *y_variance)
                    };
                    let delta = across - across_center;
                    let normalized = delta / across_variance.sqrt();
                    if normalized.abs() < 1.0 {
                        let center = along_center + covariance / across_variance * delta;
                        let half_span = radius_product / across_variance.sqrt()
                            * (1.0 - normalized * normalized).sqrt();
                        vec![(center - half_span, center + half_span)]
                    } else {
                        Vec::new()
                    }
                }
                ImageMask::Rings(_) => scan_spans(&rings, across),
            };
            let mut segments: Vec<(f64, f64, u32)> = Vec::new();

            // Round mask edges inward so coordinate formatting cannot cross the boundary.
            for (start, end) in spans {
                let start = (start * 100.0).ceil() / 100.0;
                let end = (end * 100.0).floor() / 100.0;
                for along_index in 0..along_count {
                    let pixel_start = along_offset + f64::from(along_index) * along_spacing;
                    let pixel_end = pixel_start + along_spacing;
                    let from = ((pixel_start * 100.0).round() / 100.0).max(start);
                    let to = ((pixel_end * 100.0).round() / 100.0).min(end);
                    if to <= from {
                        continue;
                    }
                    let (x, y) = if vertical {
                        (scan_index, self.image.height() - 1 - along_index)
                    } else {
                        (along_index, scan_index)
                    };
                    let intensity = self.image.get_pixel(x, y).0[0];
                    let power = self.intensity_to_power(intensity);
                    if power > 0 {
                        if let Some(last) = segments.last_mut()
                            && last.2 == power
                            && (last.1 - from).abs() < 1e-9
                        {
                            last.1 = to;
                        } else {
                            segments.push((from, to, power));
                        }
                    }
                }
            }
            if segments.is_empty() {
                continue;
            }
            if !forward {
                segments.reverse();
            }
            let Some(first) = segments.first() else {
                continue;
            };
            let Some(last) = segments.last() else {
                continue;
            };
            let from = if forward { first.0 } else { first.1 };
            let to = if forward { last.1 } else { last.0 };
            let (entry, exit) = if forward {
                (from - f64::from(OVERSCAN_MM), to + f64::from(OVERSCAN_MM))
            } else {
                (from + f64::from(OVERSCAN_MM), to - f64::from(OVERSCAN_MM))
            };
            let entry = (entry * 100.0).round() / 100.0;
            let exit = (exit * 100.0).round() / 100.0;
            if let Some(limits) = limits {
                let (along_min, along_max, across_min, across_max) = if vertical {
                    (limits.y_min, limits.y_max, limits.x_min, limits.x_max)
                } else {
                    (limits.x_min, limits.x_max, limits.y_min, limits.y_max)
                };
                outside_limits |= entry < along_min - 1e-6
                    || entry > along_max + 1e-6
                    || exit < along_min - 1e-6
                    || exit > along_max + 1e-6
                    || across < across_min - 1e-6
                    || across > across_max + 1e-6;
            }
            if !has_content {
                gcode.push_str(&format!(
                    "G0 {along_word}{entry:.2} {across_word}{across:.2} F{:.0}\n",
                    self.params.travel_rate
                ));
            } else {
                gcode.push_str(&format!(
                    "G0 {along_word}{entry:.2} {across_word}{across:.2}\n"
                ));
            }
            gcode.push_str(&format!(
                "G1 {along_word}{from:.2} S0 F{:.0} M4\n",
                self.params.feed_rate
            ));
            let mut position = from;
            for (start, end, power) in segments {
                let (segment_start, destination) =
                    if forward { (start, end) } else { (end, start) };
                if (position - segment_start).abs() > 1e-9 {
                    gcode.push_str(&format!("{along_word}{segment_start:.2} S0\n"));
                }
                gcode.push_str(&format!("{along_word}{destination:.2} S{power}\n"));
                position = destination;
            }
            gcode.push_str(&format!("{along_word}{exit:.2} S0\n"));
            has_content = true;
            if self.params.bidirectional {
                forward = !forward;
            }
        }
        if !has_content {
            gcode.push_str("; No content to engrave\n");
        }
        gcode.push_str("M5\nG0 X0 Y0\n");
        Ok((gcode, outside_limits))
    }

    fn generate_horizontal(
        &self,
        gcode: &mut String,
        pixel_width: f32,
        line_spacing: f32,
    ) -> Result<()> {
        let non_empty_rows = self.get_non_empty_rows();

        if non_empty_rows.is_empty() {
            gcode.push_str("; No content to engrave\n");
            return Ok(());
        }

        let mut left_to_right = true;
        let offset_x = self.params.offset_x.max(OVERSCAN_MM);
        let offset_y = self.params.offset_y.max(OVERSCAN_MM);

        for (row_idx, &original_y) in non_empty_rows.iter().enumerate() {
            let y_rev = self.image.height() - 1 - original_y;
            let y_pos = y_rev as f32 * line_spacing;
            let y_absolute = offset_y + y_pos;

            if row_idx == 0 {
                gcode.push_str(&format!(
                    "G0 Y{:.3} F{:.0}\n",
                    y_absolute, self.params.travel_rate
                ));
            } else {
                gcode.push_str(&format!("G0 Y{:.3}\n", y_absolute));
            }

            // Llamar a scan_line pasando también el feed rate de grabado (engraving_rate)
            self.scan_line(gcode, original_y, pixel_width, left_to_right, offset_x);

            // ELIMINADA LA PAUSA G04 QUE CAUSABA PARONES ADICIONALES

            if self.params.bidirectional {
                left_to_right = !left_to_right;
            }
        }
        Ok(())
    }

    fn scan_line(
        &self,
        gcode: &mut String,
        y: u32,
        pixel_width: f32,
        left_to_right: bool,
        offset_x: f32,
    ) {
        let width = self.image.width();

        let mut min_x = width;
        let mut max_x = 0u32;

        for x in 0..width {
            let intensity = self.image.get_pixel(x, y).0[0];
            let power = self.intensity_to_power(intensity);
            if power > 0 {
                min_x = min_x.min(x);
                max_x = max_x.max(x);
            }
        }

        if min_x == width {
            return;
        }

        let margin = 2;

        let (start_x, end_x) = if left_to_right {
            let start = min_x.saturating_sub(margin);
            let end = (max_x + margin).min(width - 1);
            (start, end)
        } else {
            let start = (max_x + margin).min(width - 1);
            let end = min_x.saturating_sub(margin);
            (start, end)
        };

        if start_x > end_x && left_to_right {
            return;
        }
        if start_x < end_x && !left_to_right {
            return;
        }

        let mut points: Vec<(f32, u32)> = Vec::new();

        if left_to_right {
            for x in start_x..=end_x {
                let intensity = self.image.get_pixel(x, y).0[0];
                let power = self.intensity_to_power(intensity);
                let x_pos = offset_x + x as f32 * pixel_width;
                points.push((x_pos, power));
            }
        } else {
            for x in (end_x..=start_x).rev() {
                let intensity = self.image.get_pixel(x, y).0[0];
                let power = self.intensity_to_power(intensity);
                let x_pos = offset_x + x as f32 * pixel_width;
                points.push((x_pos, power));
            }
        }

        if points.is_empty() {
            return;
        }

        let mut merged: Vec<(f32, f32, u32)> = Vec::new();
        let mut seg_start_x = points[0].0;
        let mut current_power = points[0].1;

        for i in 1..points.len() {
            if points[i].1 != current_power {
                merged.push((seg_start_x, points[i - 1].0, current_power));
                seg_start_x = points[i].0;
                current_power = points[i].1;
            }
        }
        if let Some(&(last_x, _)) = points.last() {
            merged.push((seg_start_x, last_x, current_power));
        }

        let overscan_dist = OVERSCAN_MM;
        let (Some(&(first_x, _, _)), Some(&(_, last_x, _))) = (merged.first(), merged.last())
        else {
            return;
        };

        let (entry_x, exit_x) = if left_to_right {
            (first_x - overscan_dist, last_x + overscan_dist)
        } else {
            (first_x + overscan_dist, last_x - overscan_dist)
        };

        // CORRECCIÓN: Aseguramos el feed rate de corte/grabado en cada inicio de línea
        gcode.push_str(&format!("G0 X{:.2}\n", entry_x));
        gcode.push_str(&format!(
            "G1 X{:.2} S0 F{:.0} M4\n",
            first_x, self.params.feed_rate
        ));

        for segment in &merged {
            gcode.push_str(&format!("X{:.2} S{}\n", segment.1, segment.2));
        }

        gcode.push_str(&format!("X{:.2} S0\n", exit_x));
    }

    fn generate_vertical(
        &self,
        gcode: &mut String,
        pixel_width: f32,
        line_spacing: f32,
    ) -> Result<()> {
        let non_empty_cols = self.get_non_empty_columns();

        if non_empty_cols.is_empty() {
            gcode.push_str("; No content to engrave\n");
            return Ok(());
        }

        let mut top_to_bottom = true;
        let offset_x = self.params.offset_x.max(OVERSCAN_MM);
        let offset_y = self.params.offset_y.max(OVERSCAN_MM);

        let cols: Vec<u32> = non_empty_cols;

        for (col_idx, &original_x) in cols.iter().enumerate() {
            let x_pos = original_x as f32 * line_spacing;
            let x_absolute = offset_x + x_pos;

            if col_idx == 0 {
                gcode.push_str(&format!(
                    "G0 X{:.3} F{:.0}\n",
                    x_absolute, self.params.travel_rate
                ));
            } else {
                gcode.push_str(&format!("G0 X{:.3}\n", x_absolute));
            }

            self.scan_column(
                gcode,
                original_x,
                x_pos, // Pasamos el x_pos calculado con line_spacing
                pixel_width,
                top_to_bottom,
                offset_y,
                x_absolute, // Pasamos directamente la coordenada absoluta X ya calculada
            );

            if self.params.bidirectional {
                top_to_bottom = !top_to_bottom;
            }
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn scan_column(
        &self,
        gcode: &mut String,
        x: u32,
        _x_pos: f32,
        pixel_width: f32,
        top_to_bottom: bool,
        offset_y: f32,
        x_absolute: f32, // Recibe la coordenada X absoluta exacta
    ) {
        let height = self.image.height();

        let mut min_y = height;
        let mut max_y = 0u32;

        for y in 0..height {
            let intensity = self.image.get_pixel(x, y).0[0];
            let power = self.intensity_to_power(intensity);
            if power > 0 {
                min_y = min_y.min(y);
                max_y = max_y.max(y);
            }
        }

        if min_y == height {
            return;
        }

        let margin = 2;

        let (start_y, end_y) = if top_to_bottom {
            let start = min_y.saturating_sub(margin);
            let end = (max_y + margin).min(height - 1);
            (start, end)
        } else {
            let start = (max_y + margin).min(height - 1);
            let end = min_y.saturating_sub(margin);
            (start, end)
        };

        let mut points: Vec<(f32, u32)> = Vec::new();

        if top_to_bottom {
            for y in start_y..=end_y {
                let intensity = self.image.get_pixel(x, y).0[0];
                let power = self.intensity_to_power(intensity);
                let flipped_y = (height - 1 - y) as f32;
                let y_pos = offset_y + flipped_y * pixel_width;
                points.push((y_pos, power));
            }
        } else {
            for y in (end_y..=start_y).rev() {
                let intensity = self.image.get_pixel(x, y).0[0];
                let power = self.intensity_to_power(intensity);
                let flipped_y = (height - 1 - y) as f32;
                let y_pos = offset_y + flipped_y * pixel_width;
                points.push((y_pos, power));
            }
        }

        if points.is_empty() {
            return;
        }

        let mut merged: Vec<(f32, f32, u32)> = Vec::new();
        let mut seg_start_y = points[0].0;
        let mut current_power = points[0].1;

        for i in 1..points.len() {
            if points[i].1 != current_power {
                merged.push((seg_start_y, points[i - 1].0, current_power));
                seg_start_y = points[i].0;
                current_power = points[i].1;
            }
        }
        if let Some(&(last_y, _)) = points.last() {
            merged.push((seg_start_y, last_y, current_power));
        }

        let overscan_dist = OVERSCAN_MM;
        let (Some(&(first_y, _, _)), Some(&(_, last_y, _))) = (merged.first(), merged.last())
        else {
            return;
        };

        let (entry_y, exit_y) = if top_to_bottom {
            (first_y + overscan_dist, last_y - overscan_dist)
        } else {
            (first_y - overscan_dist, last_y + overscan_dist)
        };

        // CORRECCIÓN: Se fuerza la velocidad de trabajo (feed_rate) al iniciar el movimiento G1 de la columna
        gcode.push_str(&format!("G0 X{:.2}\n", x_absolute));
        gcode.push_str(&format!("G0 Y{:.2}\n", entry_y));
        gcode.push_str(&format!(
            "G1 Y{:.2} S0 F{:.0} M4\n",
            first_y, self.params.feed_rate
        ));

        for segment in &merged {
            gcode.push_str(&format!("Y{:.2} S{}\n", segment.1, segment.2));
        }

        gcode.push_str(&format!("Y{:.2} S0\n", exit_y));
    }
} // impl ImageEngraver
