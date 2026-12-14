//! Shape operations (add, delete, group, copy, paste, booleans) for designer state.

use super::DesignerState;
use crate::canvas::DrawingObject;
use crate::commands::*;
use crate::model::{
    DesignPath as PathShape, DesignText as TextShape, DesignerShape, PathJoinError, Shape,
};
use crate::ops::{BooleanOp, perform_boolean};
use crate::shapes::OperationType;
use crate::{Circle, DrawingMode, Ellipse, Line, Point, Rectangle};

/// Reasons two paths cannot be joined.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JoinPathError {
    /// Two selected paths are required.
    InvalidSelection,
    /// The paths have different machining settings or group membership.
    IncompatibleSettings,
    /// The paths do not have a common open endpoint.
    NoCommonEndpoint,
    /// An endpoint has more than one possible match.
    AmbiguousEndpoint,
}

/// Reasons a shade cannot be created from the selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CreateShadeError {
    /// Exactly one selected path is required.
    InvalidSelection,
    /// The path has an open contour or no geometry.
    OpenContour,
}

/// Reasons a raster mask group cannot be created.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CreateMaskGroupError {
    /// Select exactly one raster image and one supported boundary.
    InvalidSelection,
    /// Both selected objects must be ungrouped.
    AlreadyGrouped,
}

/// Reasons a raster image's mask group cannot be resolved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MaskGroupError {
    /// The requested object is missing or is not a raster image.
    InvalidImage,
    /// A masked image does not have exactly one supported grouped boundary.
    InvalidBoundary,
}

pub(super) fn is_mask_boundary(shape: &Shape) -> bool {
    matches!(
        shape,
        Shape::Circle(_)
            | Shape::Polygon(_)
            | Shape::Rectangle(_)
            | Shape::Triangle(_)
            | Shape::Ellipse(_)
            | Shape::Path(_)
    )
}

fn is_valid_mask_selection_boundary(shape: &Shape) -> bool {
    is_mask_boundary(shape)
        && (!matches!(shape, Shape::Path(_))
            || crate::engraving::ImageEngraver::validate_mask(shape).is_ok())
}

fn same_laser_params(a: &crate::model::LaserParams, b: &crate::model::LaserParams) -> bool {
    a.feed_rate == b.feed_rate
        && a.power_percent == b.power_percent
        && a.passes == b.passes
        && a.use_global == b.use_global
}

fn compatible_for_join(a: &DrawingObject, b: &DrawingObject) -> bool {
    let (Shape::Path(a_path), Shape::Path(b_path)) = (&a.shape, &b.shape) else {
        return false;
    };
    a.group_id == b.group_id
        && a.visible == b.visible
        && a.operation_type == b.operation_type
        && a.use_custom_values == b.use_custom_values
        && a.pocket_depth == b.pocket_depth
        && a.start_depth == b.start_depth
        && a.step_down == b.step_down
        && a.step_in == b.step_in
        && a.ramp_angle == b.ramp_angle
        && a.pocket_strategy == b.pocket_strategy
        && a.raster_fill_ratio == b.raster_fill_ratio
        && a.offset == b.offset
        && a.fillet == b.fillet
        && a.chamfer == b.chamfer
        && a.use_global_laser == b.use_global_laser
        && a.tool_offset_mode == b.tool_offset_mode
        && same_laser_params(&a.laser_params, &b.laser_params)
        && same_laser_params(&a_path.laser_params, &b_path.laser_params)
}

impl DesignerState {
    fn apply_mode_defaults_to_new_object(&self, obj: &mut DrawingObject) {
        // Factory defaults from DrawingObject::new(), used below to detect
        // fields the caller hasn't customized yet (they are non-zero so the
        // usual "still at 0.0" check never applies to them).
        const FACTORY_STEP_DOWN: f32 = 1.0;
        const FACTORY_STEP_IN: f32 = 0.5;
        const FACTORY_RASTER_FILL_RATIO: f64 = 0.5;

        let default_props = &self.default_properties_shape;

        if obj.start_depth.abs() < f64::EPSILON && default_props.start_depth.abs() > f64::EPSILON {
            obj.start_depth = default_props.start_depth;
        }

        if obj.pocket_depth.abs() < f64::EPSILON && default_props.pocket_depth.abs() > f64::EPSILON
        {
            obj.pocket_depth = default_props.pocket_depth;
        }

        if (obj.step_down - FACTORY_STEP_DOWN).abs() < f32::EPSILON
            && (default_props.step_down - FACTORY_STEP_DOWN).abs() > f32::EPSILON
        {
            obj.step_down = default_props.step_down;
        }

        if (obj.step_in - FACTORY_STEP_IN).abs() < f32::EPSILON
            && (default_props.step_in - FACTORY_STEP_IN).abs() > f32::EPSILON
        {
            obj.step_in = default_props.step_in;
        }

        if obj.ramp_angle.abs() < f32::EPSILON && default_props.ramp_angle.abs() > f32::EPSILON {
            obj.ramp_angle = default_props.ramp_angle;
        }

        if obj.pocket_strategy != default_props.pocket_strategy {
            obj.pocket_strategy = default_props.pocket_strategy;
        }

        if (obj.raster_fill_ratio - FACTORY_RASTER_FILL_RATIO).abs() < f64::EPSILON
            && (default_props.raster_fill_ratio - FACTORY_RASTER_FILL_RATIO).abs() > f64::EPSILON
        {
            obj.raster_fill_ratio = default_props.raster_fill_ratio;
        }

        if obj.offset.abs() < f64::EPSILON && default_props.offset.abs() > f64::EPSILON {
            obj.offset = default_props.offset;
        }

        if obj.fillet.abs() < f64::EPSILON && default_props.fillet.abs() > f64::EPSILON {
            obj.fillet = default_props.fillet;
        }

        if obj.chamfer.abs() < f64::EPSILON && default_props.chamfer.abs() > f64::EPSILON {
            obj.chamfer = default_props.chamfer;
        }

        if !obj.use_custom_values && default_props.use_custom_values {
            obj.use_custom_values = true;
        }

        if obj.operation_type == OperationType::Profile
            && default_props.operation_type != OperationType::Profile
        {
            obj.operation_type = default_props.operation_type;
        }
    }

    fn new_object_with_mode_defaults(&self, id: u64, shape: Shape) -> DrawingObject {
        let mut obj = DrawingObject::new(id, shape);
        self.apply_mode_defaults_to_new_object(&mut obj);
        obj
    }

    /// Check if grouping is possible (at least 2 items selected, and at least one is not already in a group).
    pub fn can_group(&self) -> bool {
        let selected: Vec<_> = self.canvas.shapes().filter(|s| s.selected).collect();
        if selected.len() < 2 || self.selection_contains_mask_group() {
            return false;
        }
        selected.iter().any(|s| s.group_id.is_none())
    }

    fn selection_contains_mask_group(&self) -> bool {
        self.canvas.shapes().any(|obj| {
            matches!(&obj.shape, Shape::RasterImage(raster) if raster.mask_group)
                && (obj.selected
                    || obj.group_id.is_some_and(|group_id| {
                        self.canvas
                            .shapes()
                            .any(|member| member.selected && member.group_id == Some(group_id))
                    }))
        })
    }

    /// Check if boolean operations are possible for the selected vector shapes.
    pub fn can_perform_boolean_op(&self) -> bool {
        let mut selected = self.canvas.shapes().filter(|obj| obj.selected);
        let mut count = 0;
        selected.all(|obj| {
            count += 1;
            !matches!(obj.shape, Shape::RasterImage(_))
        }) && count >= 2
    }

    /// Check if ungrouping is possible (any selected item has a group_id).
    pub fn can_ungroup(&self) -> bool {
        self.canvas
            .shapes()
            .filter(|s| s.selected)
            .any(|s| s.group_id.is_some())
    }

    /// Deletes the selected shape(s).
    pub fn delete_selected(&mut self) {
        let ids: Vec<u64> = self
            .canvas
            .shapes()
            .filter(|s| s.selected)
            .map(|s| s.id)
            .collect();
        if ids.is_empty() {
            return;
        }

        let mut commands = Vec::new();
        for id in ids {
            commands.push(DesignerCommand::RemoveShape(RemoveShape {
                id,
                object: None,
            }));
        }

        let cmd = DesignerCommand::CompositeCommand(CompositeCommand {
            commands,
            name: "Delete Shapes".to_string(),
        });
        self.push_command(cmd);
    }

    /// Splits the selected path at its nearest vertex to `point`.
    ///
    /// # Arguments
    /// * `id` - ID of the path to split.
    /// * `point` - Design-space location of the requested vertex.
    /// * `tolerance` - Maximum distance from `point` to a path vertex.
    ///
    /// # Returns
    /// `true` when the path was divided and recorded as one undoable operation.
    pub fn split_path_at_vertex(&mut self, id: u64, point: Point, tolerance: f64) -> bool {
        let Some(original) = self
            .canvas
            .get_shape(id)
            .filter(|obj| obj.selected)
            .cloned()
        else {
            return false;
        };
        let Shape::Path(path) = &original.shape else {
            return false;
        };
        let Some((first_path, second_path)) = path.split_at_nearest_vertex(&point, tolerance)
        else {
            return false;
        };

        let first_id = self.canvas.generate_id();
        let second_id = self.canvas.generate_id();
        let mut first_object = original.clone();
        first_object.id = first_id;
        first_object.shape = Shape::Path(first_path);
        first_object.selected = true;
        let mut second_object = original;
        second_object.id = second_id;
        second_object.shape = Shape::Path(second_path);
        second_object.selected = true;

        self.push_command(DesignerCommand::CompositeCommand(CompositeCommand {
            commands: vec![
                DesignerCommand::RemoveShape(RemoveShape { id, object: None }),
                DesignerCommand::AddShape(AddShape {
                    id: first_id,
                    object: Some(first_object),
                }),
                DesignerCommand::AddShape(AddShape {
                    id: second_id,
                    object: Some(second_object),
                }),
            ],
            name: "Divide Path".to_string(),
        }));
        self.canvas.select_shape(first_id, false);
        self.canvas.select_shape(second_id, true);
        true
    }

    /// Creates a shade (filled-area object) from the single selected closed path.
    ///
    /// The original path is kept and grouped with the new shade, which has a copy
    /// of its boundary and the default raster engraving settings.
    ///
    /// # Returns
    /// The new shade ID, or an error if the selection is not one closed path.
    pub fn create_shade(&mut self) -> Result<u64, CreateShadeError> {
        let selected: Vec<DrawingObject> = self
            .canvas
            .shapes()
            .filter(|obj| obj.selected)
            .cloned()
            .collect();
        let [original] = selected.as_slice() else {
            return Err(CreateShadeError::InvalidSelection);
        };
        let Shape::Path(path) = &original.shape else {
            return Err(CreateShadeError::InvalidSelection);
        };

        let mut contours = 0;
        for event in path.render().iter() {
            match event {
                lyon::path::Event::Begin { .. } => contours += 1,
                lyon::path::Event::End { close: false, .. } => {
                    return Err(CreateShadeError::OpenContour);
                }
                _ => {}
            }
        }
        if contours == 0 {
            return Err(CreateShadeError::OpenContour);
        }

        let id = self.canvas.generate_id();
        let group_id = original
            .group_id
            .unwrap_or_else(|| self.canvas.generate_id());
        let mut object = original.clone();
        object.id = id;
        object.name = "Shade".to_string();
        object.shape = Shape::Shade(crate::model::DesignShade::new(path.clone()));
        object.selected = true;
        object.group_id = None;

        let mut before = self.canvas.shape_store.draw_order().to_vec();
        let insert_at = before
            .iter()
            .rposition(|&member_id| {
                member_id == original.id
                    || original.group_id.is_some_and(|group| {
                        self.canvas
                            .get_shape(member_id)
                            .is_some_and(|member| member.group_id == Some(group))
                    })
            })
            .map_or(before.len(), |position| position + 1);
        before.push(id);
        let mut after = before.clone();
        after.pop();
        after.insert(insert_at, id);

        self.push_command(DesignerCommand::CompositeCommand(CompositeCommand {
            commands: vec![
                DesignerCommand::AddShape(AddShape {
                    id,
                    object: Some(object),
                }),
                DesignerCommand::GroupShapes(GroupShapes {
                    ids: vec![original.id, id],
                    group_id,
                }),
                DesignerCommand::Reorder(Reorder {
                    before,
                    after,
                    name: "Order Shade".to_string(),
                }),
            ],
            name: "Create Shade".to_string(),
        }));
        self.canvas.select_shape(id, false);
        Ok(id)
    }

    /// Joins two selected paths at all common open endpoints as one undoable edit.
    ///
    /// # Arguments
    /// * `ids` - IDs of the two selected paths.
    ///
    /// # Returns
    /// An error if selection, settings, or geometry prevent joining.
    pub fn join_paths(&mut self, ids: (u64, u64)) -> Result<(), JoinPathError> {
        let a = self.canvas.get_shape(ids.0).filter(|obj| obj.selected);
        let b = self.canvas.get_shape(ids.1).filter(|obj| obj.selected);
        let (Some(a), Some(b)) = (a, b) else {
            return Err(JoinPathError::InvalidSelection);
        };
        if ids.0 == ids.1 || self.canvas.shapes().filter(|obj| obj.selected).count() != 2 {
            return Err(JoinPathError::InvalidSelection);
        }
        let (Shape::Path(first), Shape::Path(second)) = (&a.shape, &b.shape) else {
            return Err(JoinPathError::InvalidSelection);
        };
        if !compatible_for_join(a, b) {
            return Err(JoinPathError::IncompatibleSettings);
        }
        let joined = first
            .join_common_endpoints(second)
            .map_err(|error| match error {
                PathJoinError::NoCommonEndpoint => JoinPathError::NoCommonEndpoint,
                PathJoinError::AmbiguousEndpoint => JoinPathError::AmbiguousEndpoint,
            })?;
        let mut object = a.clone();
        let id = self.canvas.generate_id();
        object.id = id;
        object.shape = Shape::Path(joined);
        object.selected = true;
        self.push_command(DesignerCommand::CompositeCommand(CompositeCommand {
            commands: vec![
                DesignerCommand::RemoveShape(RemoveShape {
                    id: ids.0,
                    object: None,
                }),
                DesignerCommand::RemoveShape(RemoveShape {
                    id: ids.1,
                    object: None,
                }),
                DesignerCommand::AddShape(AddShape {
                    id,
                    object: Some(object),
                }),
            ],
            name: "Join Paths".to_string(),
        }));
        self.canvas.select_shape(id, false);
        Ok(())
    }

    /// Copies selected shapes to clipboard.
    pub fn copy_selected(&mut self) {
        self.clipboard = self
            .canvas
            .shapes()
            .filter(|s| s.selected)
            .cloned()
            .collect();
    }

    /// Pastes shapes from clipboard at specified location.
    pub fn paste_at_location(&mut self, x: f64, y: f64) {
        if self.clipboard.is_empty() {
            return;
        }

        // Calculate bounding box of clipboard items
        let mut min_x = f64::INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut max_y = f64::NEG_INFINITY;

        for obj in &self.clipboard {
            let (x1, y1, x2, y2) = obj.shape.bounds();
            min_x = min_x.min(x1);
            min_y = min_y.min(y1);
            max_x = max_x.max(x2);
            max_y = max_y.max(y2);
        }

        let center_x = (min_x + max_x) / 2.0;
        let center_y = (min_y + max_y) / 2.0;

        // Calculate offset to move center to (x, y)
        let dx = x - center_x;
        let dy = y - center_y;

        self.canvas.deselect_all();

        let mut new_ids = Vec::new();
        let mut pasted_objects = Vec::new();
        let mut group_map = std::collections::HashMap::new();

        for obj in &self.clipboard {
            let mut new_obj = obj.clone();
            let id = self.canvas.generate_id();
            new_obj.id = id;

            // Handle group ID mapping
            if let Some(gid) = obj.group_id {
                let new_gid = *group_map
                    .entry(gid)
                    .or_insert_with(|| self.canvas.generate_id());
                new_obj.group_id = Some(new_gid);
            }

            // Apply offset
            new_obj.shape.translate(dx, dy);
            new_obj.selected = true;

            new_ids.push(id);
            pasted_objects.push(Some(new_obj));
        }

        // Update selected_id to the last pasted object
        if let Some(last_id) = new_ids.last() {
            self.canvas.set_selected_id(Some(*last_id));
        }

        let cmd = DesignerCommand::PasteShapes(PasteShapes {
            ids: new_ids,
            objects: pasted_objects,
        });
        self.push_command(cmd);
    }

    /// Groups the selected shapes.
    pub fn group_selected(&mut self) {
        if self.selection_contains_mask_group() {
            return;
        }
        let ids: Vec<u64> = self
            .canvas
            .shapes()
            .filter(|s| s.selected)
            .map(|s| s.id)
            .collect();
        if ids.len() < 2 {
            return;
        }

        let group_id = self.canvas.generate_id();
        let cmd = DesignerCommand::GroupShapes(GroupShapes { ids, group_id });
        self.push_command(cmd);
    }

    fn mask_group_selection(
        &self,
    ) -> Result<(&DrawingObject, &DrawingObject), CreateMaskGroupError> {
        let mut selected = self.canvas.shapes().filter(|obj| obj.selected);
        let (Some(first), Some(second), None) = (selected.next(), selected.next(), selected.next())
        else {
            return Err(CreateMaskGroupError::InvalidSelection);
        };
        let pair = match (&first.shape, &second.shape) {
            (Shape::RasterImage(_), boundary) if is_valid_mask_selection_boundary(boundary) => {
                (first, second)
            }
            (boundary, Shape::RasterImage(_)) if is_valid_mask_selection_boundary(boundary) => {
                (second, first)
            }
            _ => return Err(CreateMaskGroupError::InvalidSelection),
        };
        if first.group_id.is_some() || second.group_id.is_some() {
            return Err(CreateMaskGroupError::AlreadyGrouped);
        }
        Ok(pair)
    }

    /// Returns whether the current selection can form a raster mask group.
    pub fn can_create_mask_group(&self) -> bool {
        self.mask_group_selection().is_ok()
    }

    /// Resolves the boundary of a raster image's mask group.
    ///
    /// # Arguments
    /// * `image_id` - Canvas object ID of the raster image.
    ///
    /// # Returns
    /// The boundary, `None` for an unmasked image, or an error for an invalid group.
    pub fn mask_boundary(&self, image_id: u64) -> Result<Option<&DrawingObject>, MaskGroupError> {
        let image = self
            .canvas
            .get_shape(image_id)
            .ok_or(MaskGroupError::InvalidImage)?;
        let Shape::RasterImage(raster) = &image.shape else {
            return Err(MaskGroupError::InvalidImage);
        };
        if !raster.mask_group {
            return Ok(None);
        }
        let group = image.group_id.ok_or(MaskGroupError::InvalidBoundary)?;
        let mut boundaries = self
            .canvas
            .shapes()
            .filter(|obj| obj.group_id == Some(group) && is_mask_boundary(&obj.shape));
        match (boundaries.next(), boundaries.next()) {
            (Some(boundary), None) => Ok(Some(boundary)),
            _ => Err(MaskGroupError::InvalidBoundary),
        }
    }

    /// Groups a selected raster image and supported boundary as a mask.
    ///
    /// The original objects are retained and the mask is preserved when
    /// saving a project.
    ///
    /// # Returns
    /// The new group ID, or an error if the selection cannot form a mask group.
    pub fn create_mask_group(&mut self) -> Result<u64, CreateMaskGroupError> {
        let (image, boundary) = self.mask_group_selection()?;
        let image = image.clone();
        let image_id = image.id;
        let boundary_id = boundary.id;
        let mut masked_image = image.clone();
        if let Shape::RasterImage(raster) = &mut masked_image.shape {
            raster.mask_group = true;
        }
        let group_id = self.canvas.generate_id();
        self.push_command(DesignerCommand::CompositeCommand(CompositeCommand {
            commands: vec![
                DesignerCommand::ChangeProperty(ChangeProperty {
                    id: image.id,
                    old_state: image,
                    new_state: masked_image,
                }),
                DesignerCommand::GroupShapes(GroupShapes {
                    ids: vec![image_id, boundary_id],
                    group_id,
                }),
            ],
            name: "Create Mask Group".to_string(),
        }));
        Ok(group_id)
    }

    /// Ungroups the selected shapes.
    pub fn ungroup_selected(&mut self) {
        let mut group_map: std::collections::HashMap<u64, Vec<u64>> =
            std::collections::HashMap::new();
        for obj in self.canvas.shapes() {
            if obj.selected
                && let Some(gid) = obj.group_id
            {
                group_map.entry(gid).or_default().push(obj.id);
            }
        }

        if group_map.is_empty() {
            return;
        }

        let mut commands = Vec::new();
        for (gid, mut ids) in group_map {
            let masked_image = self.canvas.shapes().find(|obj| {
                obj.group_id == Some(gid)
                    && matches!(&obj.shape, Shape::RasterImage(raster) if raster.mask_group)
            });
            if let Some(image) = masked_image {
                let mut unmasked_image = image.clone();
                if let Shape::RasterImage(raster) = &mut unmasked_image.shape {
                    raster.mask_group = false;
                }
                commands.push(DesignerCommand::ChangeProperty(ChangeProperty {
                    id: image.id,
                    old_state: image.clone(),
                    new_state: unmasked_image,
                }));
                ids = self
                    .canvas
                    .shapes()
                    .filter(|obj| obj.group_id == Some(gid))
                    .map(|obj| obj.id)
                    .collect();
            }
            commands.push(DesignerCommand::UngroupShapes(UngroupShapes {
                ids,
                group_id: gid,
            }));
        }

        let cmd = DesignerCommand::CompositeCommand(CompositeCommand {
            commands,
            name: "Ungroup Shapes".to_string(),
        });
        self.push_command(cmd);
    }

    /// Adds a shape to the canvas with undo/redo support.
    pub fn add_shape_with_undo(&mut self, shape: Shape) -> u64 {
        let id = self.canvas.generate_id();
        let obj = self.new_object_with_mode_defaults(id, shape);
        let cmd = DesignerCommand::AddShape(AddShape {
            id,
            object: Some(obj),
        });
        self.push_command(cmd);
        id
    }

    /// Adds a shape with an explicit start depth / pocket depth override (e.g. from
    /// DXF elevation/thickness metadata), applied before the undo snapshot is taken.
    pub fn add_shape_with_undo_and_depth(
        &mut self,
        shape: Shape,
        start_depth: f64,
        pocket_depth: f64,
    ) -> u64 {
        let id = self.canvas.generate_id();
        let mut obj = self.new_object_with_mode_defaults(id, shape);
        obj.use_custom_values = true;
        obj.start_depth = start_depth;
        obj.pocket_depth = pocket_depth;
        let cmd = DesignerCommand::AddShape(AddShape {
            id,
            object: Some(obj),
        });
        self.push_command(cmd);
        id
    }

    /// Adds a shape to the canvas at the specified position based on current mode.
    pub fn add_shape_at(&mut self, x: f64, y: f64, shift: bool, ctrl: bool) {
        match self.canvas.mode() {
            DrawingMode::Select => {
                let tolerance = 3.0 / self.canvas.zoom();
                self.canvas
                    .select_at(&Point::new(x, y), tolerance, shift, ctrl);
            }
            DrawingMode::Rectangle => {
                let id = self.canvas.generate_id();
                let rect = Rectangle::new(x, y, 60.0, 40.0);
                let obj = self.new_object_with_mode_defaults(id, Shape::Rectangle(rect));
                let cmd = DesignerCommand::AddShape(AddShape {
                    id,
                    object: Some(obj),
                });
                self.push_command(cmd);
            }
            DrawingMode::Circle => {
                let id = self.canvas.generate_id();
                let circle = Circle::new(Point::new(x, y), 25.0);
                let obj = self.new_object_with_mode_defaults(id, Shape::Circle(circle));
                let cmd = DesignerCommand::AddShape(AddShape {
                    id,
                    object: Some(obj),
                });
                self.push_command(cmd);
            }
            DrawingMode::Line => {
                let id = self.canvas.generate_id();
                let line = Line::new(Point::new(x, y), Point::new(x + 50.0, y));
                let obj = self.new_object_with_mode_defaults(id, Shape::Line(line));
                let cmd = DesignerCommand::AddShape(AddShape {
                    id,
                    object: Some(obj),
                });
                self.push_command(cmd);
            }
            DrawingMode::Ellipse => {
                let id = self.canvas.generate_id();
                let ellipse = Ellipse::new(Point::new(x, y), 40.0, 25.0);
                let obj = self.new_object_with_mode_defaults(id, Shape::Ellipse(ellipse));
                let cmd = DesignerCommand::AddShape(AddShape {
                    id,
                    object: Some(obj),
                });
                self.push_command(cmd);
            }
            DrawingMode::Polyline => {
                let id = self.canvas.generate_id();
                let center = Point::new(x, y);
                let radius = 30.0;
                let sides = 6;
                let mut vertices = Vec::with_capacity(sides);
                for i in 0..sides {
                    let angle = 2.0 * std::f64::consts::PI * (i as f64) / (sides as f64);
                    let vx = center.x + radius * angle.cos();
                    let vy = center.y + radius * angle.sin();
                    vertices.push(Point::new(vx, vy));
                }
                let path_shape = PathShape::from_points(&vertices, true); // default closed polyline
                let obj = self.new_object_with_mode_defaults(id, Shape::Path(path_shape));
                let cmd = DesignerCommand::AddShape(AddShape {
                    id,
                    object: Some(obj),
                });
                self.push_command(cmd);
            }
            DrawingMode::Text => {
                let id = self.canvas.generate_id();
                let text = TextShape::new("Text".to_string(), x, y, 20.0);
                let obj = self.new_object_with_mode_defaults(id, Shape::Text(text));
                let cmd = DesignerCommand::AddShape(AddShape {
                    id,
                    object: Some(obj),
                });
                self.push_command(cmd);
            }
            DrawingMode::Triangle => {
                let id = self.canvas.generate_id();
                let triangle = crate::model::DesignTriangle::new(Point::new(x, y), 50.0, 50.0);
                let obj = self.new_object_with_mode_defaults(id, Shape::Triangle(triangle));
                let cmd = DesignerCommand::AddShape(AddShape {
                    id,
                    object: Some(obj),
                });
                self.push_command(cmd);
            }
            DrawingMode::Polygon => {
                let id = self.canvas.generate_id();
                let polygon = crate::model::DesignPolygon::new(Point::new(x, y), 30.0, 6);
                let obj = self.new_object_with_mode_defaults(id, Shape::Polygon(polygon));
                let cmd = DesignerCommand::AddShape(AddShape {
                    id,
                    object: Some(obj),
                });
                self.push_command(cmd);
            }
            DrawingMode::Gear => {
                let id = self.canvas.generate_id();
                let gear = crate::model::DesignGear::new(Point::new(x, y), 2.0, 20);
                let obj = self.new_object_with_mode_defaults(id, Shape::Gear(gear));
                let cmd = DesignerCommand::AddShape(AddShape {
                    id,
                    object: Some(obj),
                });
                self.push_command(cmd);
            }
            DrawingMode::Sprocket => {
                let id = self.canvas.generate_id();
                let sprocket = crate::model::DesignSprocket::new(Point::new(x, y), 12.7, 15);
                let obj = self.new_object_with_mode_defaults(id, Shape::Sprocket(sprocket));
                let cmd = DesignerCommand::AddShape(AddShape {
                    id,
                    object: Some(obj),
                });
                self.push_command(cmd);
            }
            DrawingMode::Pan => {}
        }
    }

    /// Performs a boolean union on selected shapes.
    pub fn perform_boolean_union(&mut self) {
        self.perform_boolean_op(BooleanOp::Union, "Union");
    }

    /// Performs a boolean difference on selected shapes.
    pub fn perform_boolean_difference(&mut self) {
        self.perform_boolean_op(BooleanOp::Difference, "Difference");
    }

    /// Performs a boolean intersection on selected shapes.
    pub fn perform_boolean_intersection(&mut self) {
        self.perform_boolean_op(BooleanOp::Intersection, "Intersection");
    }

    fn perform_boolean_op(&mut self, op: BooleanOp, name: &str) {
        if !self.can_perform_boolean_op() {
            tracing::warn!("Boolean operation requires at least two non-raster shapes");
            return;
        }
        let selected: Vec<_> = self
            .canvas
            .shapes()
            .filter(|s| s.selected)
            .cloned()
            .collect();

        let mut result_shape = selected[0].shape.clone();

        for item in &selected[1..] {
            result_shape = perform_boolean(
                &result_shape,
                &item.shape,
                match op {
                    BooleanOp::Union => BooleanOp::Union,
                    BooleanOp::Difference => BooleanOp::Difference,
                    BooleanOp::Intersection => BooleanOp::Intersection,
                },
            );
        }

        let new_id = self.canvas.generate_id();
        let mut new_obj = self.new_object_with_mode_defaults(new_id, result_shape);
        new_obj.selected = true;

        let mut commands = Vec::new();
        for obj in selected {
            commands.push(DesignerCommand::RemoveShape(RemoveShape {
                id: obj.id,
                object: Some(obj),
            }));
        }
        commands.push(DesignerCommand::AddShape(AddShape {
            id: new_id,
            object: Some(new_obj),
        }));

        let cmd = DesignerCommand::CompositeCommand(CompositeCommand {
            commands,
            name: name.to_string(),
        });
        self.push_command(cmd);
    }
}
