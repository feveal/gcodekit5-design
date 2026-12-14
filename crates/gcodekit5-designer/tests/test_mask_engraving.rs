//! Regression tests for masked raster engraving and mask group toolpaths.

use gcodekit5_designer::DesignerState;
use gcodekit5_designer::engraving::{
    EngravingParams, HalftoneMethod, ImageEngraver, ScanDirection,
};
use gcodekit5_designer::gcode_gen::MachineLimits;
use gcodekit5_designer::model::{
    DesignCircle, DesignEllipse, DesignPath, DesignPolygon, DesignRectangle, DesignTriangle,
    DesignerShape, Point, RasterImage, Shape,
};
use image::{DynamicImage, GrayImage, ImageFormat, Luma};
use lyon::math::point;
use lyon::path::Path;
use std::io::Cursor;

fn encode_image(image: GrayImage) -> Vec<u8> {
    let mut bytes = Cursor::new(Vec::new());
    DynamicImage::ImageLuma8(image)
        .write_to(&mut bytes, ImageFormat::Png)
        .unwrap();
    bytes.into_inner()
}

#[test]
fn test_raster_mirror_matches_reflected_pixels_and_undo() {
    let pixels = GrayImage::from_raw(3, 2, vec![0, 40, 100, 160, 210, 255]).unwrap();
    let scratch = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/temp");
    std::fs::create_dir_all(&scratch).unwrap();
    let dir = tempfile::tempdir_in(scratch).unwrap();
    let image_path = dir.path().join("asymmetric.png");
    std::fs::write(&image_path, encode_image(pixels.clone())).unwrap();
    for horizontal in [true, false] {
        let mut state = DesignerState::new();
        let mut raster = RasterImage::new(
            0,
            Point::new(10.0, 20.0),
            3.0,
            2.0,
            encode_image(pixels.clone()),
            Some(image_path.clone()),
        );
        raster.ppi = 25.4;
        let id = state.add_shape_with_undo(Shape::RasterImage(raster));
        state.canvas.select_shape(id, false);
        let original = state.generate_gcode(None);
        if horizontal {
            state.mirror_selected_x();
        } else {
            state.mirror_selected_y();
        }
        let mirrored = state.generate_gcode(None);
        assert_ne!(mirrored, original);

        let obj = state.canvas.get_shape(id).unwrap();
        let Shape::RasterImage(ref reflected) = obj.shape else {
            panic!("expected raster");
        };
        assert_eq!((reflected.center.x, reflected.center.y), (10.0, 20.0));
        assert_eq!(
            (reflected.mirror_x, reflected.mirror_y),
            (horizontal, !horizontal)
        );
        let json = serde_json::to_string(
            &gcodekit5_designer::serialization::DesignFile::from_drawing_object(obj),
        )
        .unwrap();
        let saved: gcodekit5_designer::serialization::ShapeData =
            serde_json::from_str(&json).unwrap();
        let restored =
            gcodekit5_designer::serialization::DesignFile::to_drawing_object(&saved, 1).unwrap();
        let Shape::RasterImage(restored) = restored.shape else {
            panic!("expected raster");
        };
        assert_eq!(
            (restored.mirror_x, restored.mirror_y),
            (horizontal, !horizontal)
        );
        assert!(!restored.image_data.is_empty());
        let mut reloaded = DesignerState::new();
        let restored_id = reloaded.add_shape_with_undo(Shape::RasterImage(restored));
        reloaded.canvas.select_shape(restored_id, false);
        assert_eq!(mirrored, reloaded.generate_gcode(None));

        let mut reference = DesignerState::new();
        let mut raster = reflected.clone();
        raster.mirror_x = false;
        raster.mirror_y = false;
        raster.original_path = None;
        raster.image_data = encode_image(if horizontal {
            image::imageops::flip_horizontal(&pixels)
        } else {
            image::imageops::flip_vertical(&pixels)
        });
        let reference_id = reference.add_shape_with_undo(Shape::RasterImage(raster));
        reference.canvas.select_shape(reference_id, false);
        assert_eq!(mirrored, reference.generate_gcode(None));

        state.undo();
        assert_eq!(state.generate_gcode(None), original);
        state.redo();
        assert_eq!(state.generate_gcode(None), mirrored);
        if horizontal {
            state.mirror_selected_x();
        } else {
            state.mirror_selected_y();
        }
        assert_eq!(state.generate_gcode(None), original);
    }
}

#[test]
fn test_raster_mirror_selection_position_and_legacy_serialization() {
    use gcodekit5_designer::serialization::{DesignFile, ShapeData};

    let mut state = DesignerState::new();
    let id = state.add_shape_with_undo(Shape::RasterImage(RasterImage::new(
        0,
        Point::new(3.0, 4.0),
        2.0,
        2.0,
        Vec::new(),
        None,
    )));
    let other =
        state.add_shape_with_undo(Shape::Rectangle(DesignRectangle::new(9.0, 3.0, 2.0, 2.0)));
    state.canvas.deselect_all();
    state.canvas.select_shape(id, false);
    state.canvas.select_shape(other, true);
    state.mirror_selected_x();
    let obj = state.canvas.get_shape(id).unwrap();
    let Shape::RasterImage(ref raster) = obj.shape else {
        panic!("expected raster")
    };
    assert_eq!((raster.center.x, raster.center.y), (10.0, 4.0));
    let mut legacy = serde_json::to_value(DesignFile::from_drawing_object(obj)).unwrap();
    legacy.as_object_mut().unwrap().remove("mirror_x");
    legacy.as_object_mut().unwrap().remove("mirror_y");
    let legacy: ShapeData = serde_json::from_value(legacy).unwrap();
    assert!(!legacy.mirror_x && !legacy.mirror_y);
}

fn image(width: u32, height: u32, value: u8) -> DynamicImage {
    DynamicImage::ImageLuma8(GrayImage::from_pixel(width, height, Luma([value])))
}

fn params(direction: ScanDirection) -> EngravingParams {
    EngravingParams {
        width_mm: 10.0,
        height_mm: Some(10.0),
        ppi: 25.4,
        offset_x: 2.0,
        offset_y: 2.0,
        min_power: 20.0,
        max_power: 80.0,
        scan_direction: direction,
        ..EngravingParams::default()
    }
}

fn burned_segments(gcode: &str) -> Vec<(Point, Point, u32)> {
    let mut position = Point::new(0.0, 0.0);
    let mut power = 0;
    let mut laser_on = false;
    let mut linear = false;
    let mut segments = Vec::new();
    for line in gcode.lines().map(|line| line.split(';').next().unwrap()) {
        let mut next = position;
        let mut moves = false;
        for word in line.split_whitespace() {
            if let Some(value) = word.strip_prefix('X') {
                next.x = value.parse().unwrap();
                moves = true;
            } else if let Some(value) = word.strip_prefix('Y') {
                next.y = value.parse().unwrap();
                moves = true;
            } else if let Some(value) = word.strip_prefix('S') {
                power = value.parse().unwrap();
            } else {
                match word {
                    "M3" | "M4" => laser_on = true,
                    "M5" => laser_on = false,
                    "G0" | "G00" => linear = false,
                    "G1" | "G01" => linear = true,
                    _ => {}
                }
            }
        }
        if moves && laser_on && power > 0 {
            assert!(linear, "rapid move with laser on: {line}");
            segments.push((position, next, power));
        }
        if moves {
            position = next;
        }
    }
    segments
}

fn inside_convex_boundary(boundary: &Shape, point: Point) -> bool {
    let vertices: Vec<_> = boundary
        .render()
        .iter()
        .filter_map(|event| match event {
            lyon::path::Event::Begin { at } => Some(at),
            lyon::path::Event::Line { to, .. } => Some(to),
            _ => None,
        })
        .collect();
    let mut positive = false;
    let mut negative = false;
    for (index, from) in vertices.iter().enumerate() {
        let to = vertices[(index + 1) % vertices.len()];
        let dx = f64::from(to.x - from.x);
        let dy = f64::from(to.y - from.y);
        let cross = dx * (point.y - f64::from(from.y)) - dy * (point.x - f64::from(from.x));
        positive |= cross > 1e-6;
        negative |= cross < -1e-6;
    }
    !positive || !negative
}

#[test]
fn test_mask_engraving_rectangle_and_triangle_stays_inside_rotated_boundaries() {
    let mut rectangle = DesignRectangle::new(4.0, 4.0, 6.0, 5.0);
    rectangle.rotation = 32.0;
    for corner in 0..4 {
        let mut triangle = DesignTriangle::new_with_corner(Point::new(7.0, 7.0), 6.0, 5.0, corner);
        triangle.rotation = 27.0;
        for boundary in [
            Shape::Rectangle(rectangle.clone()),
            Shape::Triangle(triangle),
        ] {
            for direction in [ScanDirection::Horizontal, ScanDirection::Vertical] {
                for bidirectional in [false, true] {
                    let mut settings = params(direction);
                    settings.ppi = 101.6;
                    settings.bidirectional = bidirectional;
                    let gcode = ImageEngraver::from_image(image(10, 10, 255), settings)
                        .unwrap()
                        .with_mask(&boundary)
                        .unwrap()
                        .generate_gcode()
                        .unwrap();
                    let segments = burned_segments(&gcode);
                    assert!(!segments.is_empty());
                    for (from, to, _) in segments {
                        assert!(inside_convex_boundary(&boundary, from), "{from:?}\n{gcode}");
                        assert!(inside_convex_boundary(&boundary, to), "{to:?}\n{gcode}");
                    }
                }
            }
        }
    }
    rectangle.corner_radius = 1.0;
    assert!(ImageEngraver::validate_mask(&Shape::Rectangle(rectangle)).is_err());
}

#[test]
fn test_mask_engraving_rotated_ellipse_stays_inside_boundary() {
    for (rx, ry, angle) in [
        (4.1, 2.3, 0.0_f64),
        (4.1, 2.3, 37.0),
        (1.2, 4.6, -29.0),
        (3.0, 0.2, 82.0),
    ] {
        let mut ellipse = DesignEllipse::new(Point::new(7.123, 6.789), rx, ry);
        ellipse.rotation = angle;
        for direction in [ScanDirection::Horizontal, ScanDirection::Vertical] {
            for bidirectional in [false, true] {
                let mut settings = params(direction);
                settings.ppi = 254.0;
                settings.bidirectional = bidirectional;
                let gcode = ImageEngraver::from_image(image(10, 10, 255), settings)
                    .unwrap()
                    .with_mask(&Shape::Ellipse(ellipse.clone()))
                    .unwrap()
                    .generate_gcode()
                    .unwrap();
                let segments = burned_segments(&gcode);
                assert!(!segments.is_empty(), "{rx} {ry} {angle}");
                let (sin, cos) = angle.to_radians().sin_cos();
                for (from, to, _) in segments {
                    for point in [from, to] {
                        let dx = point.x - ellipse.center.x;
                        let dy = point.y - ellipse.center.y;
                        let local_x = dx * cos + dy * sin;
                        let local_y = -dx * sin + dy * cos;
                        let distance = (local_x / rx).powi(2) + (local_y / ry).powi(2);
                        assert!(distance <= 1.0 + 1e-10, "{point:?} {distance}\n{gcode}");
                    }
                }
            }
        }
    }
    let invalid = Shape::Ellipse(DesignEllipse::new(Point::new(0.0, 0.0), 0.0, 2.0));
    assert!(ImageEngraver::validate_mask(&invalid).is_err());
}

#[test]
fn test_mask_engraving_circle_keeps_powered_moves_inside_for_all_scans() {
    let circle = DesignCircle::new(Point::new(7.5, 7.5), 3.5);
    for direction in [ScanDirection::Horizontal, ScanDirection::Vertical] {
        for bidirectional in [false, true] {
            for invert in [false, true] {
                let mut settings = params(direction);
                settings.bidirectional = bidirectional;
                settings.invert = invert;
                let gcode = ImageEngraver::from_image(image(10, 10, 255), settings)
                    .unwrap()
                    .with_mask(&Shape::Circle(circle.clone()))
                    .unwrap()
                    .generate_gcode()
                    .unwrap();
                let segments = burned_segments(&gcode);
                assert!(!segments.is_empty());
                for (from, to, power) in segments {
                    assert!(power > 0);
                    for point in [from, to] {
                        assert!(
                            circle.contains_point(point, 1e-6),
                            "burn outside circle at {point:?}: {gcode}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn test_mask_engraving_polygon_halftone_and_zero_origin() {
    let mut polygon = DesignPolygon::new(Point::new(2.0, 2.0), 1.8, 4);
    polygon.rotation = 45.0;
    for direction in [ScanDirection::Horizontal, ScanDirection::Vertical] {
        let mut settings = params(direction);
        settings.width_mm = 4.0;
        settings.height_mm = Some(4.0);
        settings.offset_x = 0.0;
        settings.offset_y = 0.0;
        settings.halftone = HalftoneMethod::Threshold;
        let gcode = ImageEngraver::from_image(image(4, 4, 255), settings)
            .unwrap()
            .with_mask(&Shape::Polygon(polygon.clone()))
            .unwrap()
            .generate_gcode()
            .unwrap();
        let segments = burned_segments(&gcode);
        assert!(!segments.is_empty(), "{gcode}");
        for (from, to, _) in segments {
            for point in [from, to] {
                assert!(
                    point.x >= 0.0 && point.x <= 4.0 && point.y >= 0.0 && point.y <= 4.0,
                    "burn outside image at {point:?}"
                );
                let delta = 2.0_f64.sqrt() * 0.9 + 1e-6;
                assert!(
                    (point.x - 2.0).abs() <= delta && (point.y - 2.0).abs() <= delta,
                    "burn outside rotated polygon at {point:?}"
                );
            }
        }
    }
}

#[test]
fn test_mask_engraving_disjoint_mask_has_no_burns() {
    let boundary = Shape::Circle(DesignCircle::new(Point::new(100.0, 100.0), 1.0));
    let gcode = ImageEngraver::from_image(image(10, 10, 255), params(ScanDirection::Horizontal))
        .unwrap()
        .with_mask(&boundary)
        .unwrap()
        .generate_gcode()
        .unwrap();
    assert!(gcode.contains("; No content to engrave"));
    assert!(burned_segments(&gcode).is_empty());
}

#[test]
fn test_mask_engraving_preserves_nonintegral_image_dimensions() {
    let boundary = Shape::Circle(DesignCircle::new(Point::new(4.0, 4.0), 20.0));
    for direction in [ScanDirection::Horizontal, ScanDirection::Vertical] {
        let mut settings = params(direction);
        settings.width_mm = 4.5;
        settings.height_mm = Some(5.5);
        let gcode = ImageEngraver::from_image(image(5, 6, 255), settings)
            .unwrap()
            .with_mask(&boundary)
            .unwrap()
            .generate_gcode()
            .unwrap();
        let extent = burned_segments(&gcode)
            .iter()
            .flat_map(|(from, to, _)| [from, to])
            .map(|point| match direction {
                ScanDirection::Horizontal => point.x,
                ScanDirection::Vertical => point.y,
            })
            .fold(f64::NEG_INFINITY, f64::max);
        let expected = match direction {
            ScanDirection::Horizontal => 6.5,
            ScanDirection::Vertical => 7.5,
        };
        assert!((extent - expected).abs() < 1e-8, "{gcode}");
    }
}

#[test]
fn test_mask_engraving_varied_circles_and_resolutions() {
    for (x, y, radius, ppi) in [(5.123, 6.789, 0.81, 254.0), (7.12, 4.65, 3.53, 101.6)] {
        let circle = DesignCircle::new(Point::new(x, y), radius);
        for direction in [ScanDirection::Horizontal, ScanDirection::Vertical] {
            let mut settings = params(direction);
            settings.ppi = ppi;
            let gcode = ImageEngraver::from_image(image(10, 10, 180), settings)
                .unwrap()
                .with_mask(&Shape::Circle(circle.clone()))
                .unwrap()
                .generate_gcode()
                .unwrap();
            let segments = burned_segments(&gcode);
            assert!(!segments.is_empty());
            for (from, to, _) in segments {
                assert!(circle.contains_point(from, 1e-8), "{from:?}");
                assert!(circle.contains_point(to, 1e-8), "{to:?}");
            }
        }
    }
}

#[test]
fn test_mask_engraving_path_holes_and_curves() {
    let mut builder = Path::builder();
    for (lo, hi) in [(2.0, 12.0), (5.0, 9.0)] {
        builder.begin(point(lo, lo));
        builder.line_to(point(hi, lo));
        builder.line_to(point(hi, hi));
        builder.line_to(point(lo, hi));
        builder.end(true);
    }
    let boundary = Shape::Path(DesignPath::from_lyon_path(&builder.build()));
    for direction in [ScanDirection::Horizontal, ScanDirection::Vertical] {
        let gcode = ImageEngraver::from_image(image(10, 10, 255), params(direction))
            .unwrap()
            .with_mask(&boundary)
            .unwrap()
            .generate_gcode()
            .unwrap();
        let segments = burned_segments(&gcode);
        assert!(!segments.is_empty());
        for (from, to, _) in segments {
            assert!(
                !(from.y > 5.0 && from.y < 9.0 && from.x.min(to.x) < 9.0 && from.x.max(to.x) > 5.0)
                    && !(from.x > 5.0
                        && from.x < 9.0
                        && from.y.min(to.y) < 9.0
                        && from.y.max(to.y) > 5.0),
                "burn across hole from {from:?} to {to:?}"
            );
        }
    }

    let mut builder = Path::builder();
    builder.begin(point(2.0, 2.0));
    builder.quadratic_bezier_to(point(7.0, 12.0), point(12.0, 2.0));
    builder.end(true);
    let curved = Shape::Path(DesignPath::from_lyon_path(&builder.build()));
    assert!(ImageEngraver::validate_mask(&curved).is_err());
    let mut state = DesignerState::new();
    let image_id = state.add_shape_with_undo(Shape::RasterImage(RasterImage::default()));
    let boundary_id = state.add_shape_with_undo(curved);
    state.canvas.deselect_all();
    state.canvas.select_shape(image_id, false);
    state.canvas.select_shape(boundary_id, true);
    assert!(!state.can_create_mask_group());
}

#[test]
fn test_mask_engraving_uses_compact_modal_scanlines() {
    let mut pixels = GrayImage::new(8, 8);
    for (x, y, pixel) in pixels.enumerate_pixels_mut() {
        *pixel = Luma([[0, 64, 255, 0, 180, 0, 255, 64][((x + y) % 8) as usize]]);
    }
    let boundary = Shape::Circle(DesignCircle::new(Point::new(6.0, 6.0), 20.0));
    for direction in [ScanDirection::Horizontal, ScanDirection::Vertical] {
        let mut settings = params(direction);
        settings.width_mm = 8.0;
        settings.height_mm = Some(8.0);
        settings.min_power = 0.0;
        let gcode = ImageEngraver::from_image(DynamicImage::ImageLuma8(pixels.clone()), settings)
            .unwrap()
            .with_mask(&boundary)
            .unwrap()
            .generate_gcode()
            .unwrap();
        let burns = burned_segments(&gcode);
        match direction {
            ScanDirection::Horizontal => assert!(gcode.contains("G0 X-0.50 Y2.00"), "{gcode}"),
            ScanDirection::Vertical => assert!(gcode.contains("G0 Y12.50 X9.00"), "{gcode}"),
        }
        assert!(
            burns
                .iter()
                .map(|segment| segment.2)
                .collect::<std::collections::BTreeSet<_>>()
                .len()
                > 1
        );
        assert_eq!(
            gcode.lines().filter(|line| line.starts_with("G1 ")).count(),
            8,
            "{gcode}"
        );
        assert_eq!(
            gcode.lines().filter(|line| line.starts_with("G0 ")).count(),
            9,
            "{gcode}"
        );
        assert!(
            gcode.lines().filter(|line| line.ends_with(" S0")).count() > 8,
            "{gcode}"
        );
        for word in gcode.lines().flat_map(str::split_whitespace) {
            if let Some(coordinate) = word.strip_prefix('X').or_else(|| word.strip_prefix('Y'))
                && let Some((_, decimals)) = coordinate.split_once('.')
            {
                assert_eq!(decimals.len(), 2, "{word}");
            }
        }
    }
}

#[test]
fn test_mask_engraving_overscan_reports_machine_limits() {
    let mut png = Cursor::new(Vec::new());
    image(4, 4, 255)
        .write_to(&mut png, ImageFormat::Png)
        .unwrap();
    for direction in ["horizontal", "vertical"] {
        let mut state = DesignerState::new();
        let mut raster = RasterImage::new(
            0,
            Point::new(3.0, 3.0),
            4.0,
            4.0,
            png.get_ref().clone(),
            None,
        );
        raster.ppi = 25.4;
        raster.invert = false;
        raster.scan_direction = direction.to_string();
        let image_id = state.add_shape_with_undo(Shape::RasterImage(raster));
        let circle_id =
            state.add_shape_with_undo(Shape::Circle(DesignCircle::new(Point::new(3.0, 3.0), 3.0)));
        state.canvas.deselect_all();
        state.canvas.select_shape(image_id, false);
        state.canvas.select_shape(circle_id, true);
        state.create_mask_group().unwrap();

        for (min, max, expected) in [(0.0, 10.0, true), (-2.0, 6.0, true), (-2.0, 10.0, false)] {
            let limits = MachineLimits {
                x_min: min,
                x_max: max,
                y_min: min,
                y_max: max,
            };
            let (gcode, warning) = state.generate_gcode_with_warning_info(Some(limits));
            assert_eq!(warning, expected, "{direction}: {gcode}");
            assert_eq!(gcode.contains("WARNING: OUT OF LIMITS"), expected);
            assert!(!burned_segments(&gcode).is_empty());
        }
    }
}

#[test]
fn test_mask_group_gcode_skips_boundary_and_rejects_missing_boundary() {
    let mut png = Cursor::new(Vec::new());
    image(10, 10, 255)
        .write_to(&mut png, ImageFormat::Png)
        .unwrap();
    let mut state = DesignerState::new();
    let mut raster = RasterImage::new(
        0,
        Point::new(7.0, 7.0),
        10.0,
        10.0,
        png.into_inner(),
        Some("missing-image.png".into()),
    );
    raster.ppi = 25.4;
    raster.invert = false;
    let image_id = state.add_shape_with_undo(Shape::RasterImage(raster));
    let circle_id =
        state.add_shape_with_undo(Shape::Circle(DesignCircle::new(Point::new(7.0, 7.0), 3.0)));
    let rectangle_id =
        state.add_shape_with_undo(Shape::Rectangle(DesignRectangle::new(20.0, 20.0, 2.0, 2.0)));
    state.canvas.deselect_all();
    state.canvas.select_shape(image_id, false);
    state.canvas.select_shape(circle_id, true);
    state.create_mask_group().unwrap();
    let selected_gcode = state.generate_gcode(None);
    assert!(!burned_segments(&selected_gcode).is_empty());
    state.canvas.deselect_all();
    let gcode = state.generate_gcode(None);
    assert!(gcode.contains(&format!("Raster Image ID={image_id}")));
    assert!(!gcode.contains(&format!("Shape ID={circle_id},")));
    assert!(gcode.contains(&format!("Shape ID={rectangle_id},")));

    state.canvas.remove_shape_return(circle_id);
    let gcode = state.generate_gcode(None);
    assert!(gcode.contains("; ERROR: Invalid raster mask; image not engraved"));
    assert!(!gcode.contains(&format!("Raster Image ID={image_id}")));
}

#[test]
fn test_mask_group_new_boundaries_engrave_image_without_outline() {
    let mut png = Cursor::new(Vec::new());
    image(10, 10, 255)
        .write_to(&mut png, ImageFormat::Png)
        .unwrap();
    for boundary in [
        Shape::Rectangle(DesignRectangle::new(4.0, 4.0, 6.0, 5.0)),
        Shape::Triangle(DesignTriangle::new(Point::new(7.0, 7.0), 6.0, 5.0)),
        Shape::Ellipse(DesignEllipse::new(Point::new(7.0, 7.0), 3.0, 2.0)),
    ] {
        let mut state = DesignerState::new();
        let mut raster = RasterImage::new(
            0,
            Point::new(7.0, 7.0),
            10.0,
            10.0,
            png.get_ref().clone(),
            None,
        );
        raster.ppi = 25.4;
        raster.invert = false;
        let image_id = state.add_shape_with_undo(Shape::RasterImage(raster));
        let boundary_id = state.add_shape_with_undo(boundary);
        state.canvas.deselect_all();
        state.canvas.select_shape(image_id, false);
        state.canvas.select_shape(boundary_id, true);
        state.create_mask_group().unwrap();
        let gcode = state.generate_gcode(None);
        assert!(
            gcode.contains(&format!("Raster Image ID={image_id}")),
            "{gcode}"
        );
        assert!(
            !gcode.contains(&format!("Shape ID={boundary_id},")),
            "{gcode}"
        );
        assert!(!burned_segments(&gcode).is_empty(), "{gcode}");
    }
}

#[test]
fn test_mask_closed_polyline_round_trip_and_invalid_open_boundary() {
    let scratch = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/temp");
    std::fs::create_dir_all(&scratch).unwrap();
    let dir = tempfile::tempdir_in(scratch).unwrap();
    let image_path = dir.path().join("image.png");
    let design_path = dir.path().join("design.gckd");
    image(10, 10, 255).save(&image_path).unwrap();
    let mut png = Cursor::new(Vec::new());
    image(10, 10, 255)
        .write_to(&mut png, ImageFormat::Png)
        .unwrap();
    for angle in [0.0, 27.0] {
        for direction in ["horizontal", "vertical"] {
            let mut state = DesignerState::new();
            let mut raster = RasterImage::new(
                0,
                Point::new(7.0, 7.0),
                10.0,
                10.0,
                png.get_ref().clone(),
                Some(image_path.clone()),
            );
            raster.ppi = 101.6;
            raster.invert = false;
            raster.scan_direction = direction.to_string();
            let image_id = state.add_shape_with_undo(Shape::RasterImage(raster));
            let mut path = DesignPath::from_points(
                &[
                    Point::new(3.0, 3.0),
                    Point::new(11.0, 3.0),
                    Point::new(11.0, 11.0),
                    Point::new(8.0, 11.0),
                    Point::new(8.0, 6.0),
                    Point::new(6.0, 6.0),
                    Point::new(6.0, 11.0),
                    Point::new(3.0, 11.0),
                ],
                true,
            );
            path.rotation = angle;
            let boundary_id = state.add_shape_with_undo(Shape::Path(path));
            state.canvas.deselect_all();
            state.canvas.select_shape(image_id, false);
            state.canvas.select_shape(boundary_id, true);
            state.create_mask_group().unwrap();
            let expected = state.generate_gcode(None);
            assert!(!burned_segments(&expected).is_empty());
            assert!(!expected.contains(&format!("Shape ID={boundary_id},")));
            if angle == 0.0 {
                for (from, to, _) in burned_segments(&expected) {
                    assert!(
                        !(from.y > 6.0
                            && from.y < 11.0
                            && from.x.min(to.x) < 8.0
                            && from.x.max(to.x) > 6.0)
                            && !(from.x > 6.0
                                && from.x < 8.0
                                && from.y.min(to.y) < 11.0
                                && from.y.max(to.y) > 6.0),
                        "burn across notch from {from:?} to {to:?}"
                    );
                }
            }
            state.save_to_file(&design_path).unwrap();
            let mut restored = DesignerState::new();
            restored.load_from_file(&design_path).unwrap();
            assert_eq!(
                restored.mask_boundary(image_id).unwrap().unwrap().id,
                boundary_id
            );
            assert_eq!(restored.generate_gcode(None), expected);

            let Shape::Path(path) = &mut restored.canvas.get_shape_mut(boundary_id).unwrap().shape
            else {
                panic!("expected path");
            };
            path.set_closed(false);
            let invalid = restored.generate_gcode(None);
            assert!(invalid.contains("; ERROR: Masked raster image not engraved"));
            assert!(!invalid.contains(&format!("Shape ID={boundary_id},")));
            assert!(burned_segments(&invalid).is_empty());
        }
    }
}

#[test]
fn test_mask_group_survives_project_save_load_and_ungroup() {
    let scratch = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/temp");
    std::fs::create_dir_all(&scratch).unwrap();
    let dir = tempfile::tempdir_in(scratch).unwrap();
    let image_path = dir.path().join("image.png");
    let design_path = dir.path().join("design.gckd");
    image(10, 10, 255).save(&image_path).unwrap();
    let mut png = Cursor::new(Vec::new());
    image(10, 10, 255)
        .write_to(&mut png, ImageFormat::Png)
        .unwrap();

    let mut state = DesignerState::new();
    let mut raster = RasterImage::new(
        0,
        Point::new(7.0, 7.0),
        10.0,
        10.0,
        png.into_inner(),
        Some(image_path),
    );
    raster.ppi = 25.4;
    raster.invert = false;
    raster.feed_rate = 10000.0;
    raster.max_power = 20.0;
    let image_id = state.add_shape_with_undo(Shape::RasterImage(raster));
    let boundary_id =
        state.add_shape_with_undo(Shape::Circle(DesignCircle::new(Point::new(7.0, 7.0), 3.0)));
    let rect1 = state.canvas.add_rectangle(30.0, 30.0, 2.0, 2.0);
    let rect2 = state.canvas.add_rectangle(35.0, 30.0, 2.0, 2.0);
    state.canvas.deselect_all();
    state.canvas.select_shape(image_id, false);
    state.canvas.select_shape(boundary_id, true);
    let group = state.create_mask_group().unwrap();
    let gcode_before = state.generate_gcode(None);
    assert!(!burned_segments(&gcode_before).is_empty());
    state.save_to_file(&design_path).unwrap();

    let mut restored = DesignerState::new();
    restored.load_from_file(&design_path).unwrap();
    assert_eq!(
        restored.mask_boundary(image_id).unwrap().unwrap().id,
        boundary_id
    );
    let Shape::RasterImage(raster) = &restored.canvas.get_shape(image_id).unwrap().shape else {
        panic!("expected raster image");
    };
    assert_eq!(raster.feed_rate, 10000.0);
    assert_eq!(raster.max_power, 20.0);
    assert!(!raster.image_data.is_empty());
    restored.canvas.deselect_all();
    restored.canvas.select_shape(image_id, false);
    restored.canvas.select_shape(boundary_id, true);
    assert_eq!(restored.generate_gcode(None), gcode_before);

    restored.canvas.deselect_all();
    restored.canvas.select_shape(rect1, false);
    restored.canvas.select_shape(rect2, true);
    restored.group_selected();
    assert_ne!(
        restored.canvas.get_shape(rect1).unwrap().group_id,
        Some(group)
    );
    assert_eq!(
        restored.mask_boundary(image_id).unwrap().unwrap().id,
        boundary_id
    );

    restored.canvas.deselect_all();
    restored.canvas.select_shape(image_id, false);
    restored.ungroup_selected();
    assert!(restored.mask_boundary(image_id).unwrap().is_none());
    assert!(
        restored
            .canvas
            .get_shape(boundary_id)
            .unwrap()
            .group_id
            .is_none()
    );
    restored.undo();
    assert_eq!(
        restored.mask_boundary(image_id).unwrap().unwrap().id,
        boundary_id
    );
}

#[test]
fn test_legacy_grouped_image_without_mask_marker_remains_unmasked() {
    use gcodekit5_designer::canvas::DrawingObject;
    use gcodekit5_designer::serialization::{DesignFile, ShapeData};

    let mut object = DrawingObject::new(1, Shape::RasterImage(RasterImage::default()));
    object.group_id = Some(3);
    let mut json = serde_json::to_value(DesignFile::from_drawing_object(&object)).unwrap();
    json.as_object_mut().unwrap().remove("mask_group");
    let legacy: ShapeData = serde_json::from_value(json).unwrap();
    let restored = DesignFile::to_drawing_object(&legacy, 1).unwrap();
    let Shape::RasterImage(raster) = restored.shape else {
        panic!("expected raster image");
    };
    assert!(!raster.mask_group);
    assert_eq!(restored.group_id, Some(3));
}
