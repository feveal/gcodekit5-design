use gcodekit5_designer::DesignerState;
use gcodekit5_designer::designer_state::JoinPathError;
use gcodekit5_designer::model::{DesignPath, DesignerShape, PathJoinError, Point, Shape};

fn make_path(data: &str) -> DesignPath {
    DesignPath::from_svg_path(data).expect("valid SVG path")
}

fn vertices(path: &DesignPath) -> Vec<Vec<(f32, f32)>> {
    let mut contours: Vec<Vec<(f32, f32)>> = Vec::new();
    for event in path.render().iter() {
        match event {
            lyon::path::Event::Begin { at } => contours.push(vec![(at.x, at.y)]),
            lyon::path::Event::Line { to, .. } => {
                if let Some(contour) = contours.last_mut() {
                    contour.push((to.x, to.y));
                }
            }
            lyon::path::Event::Quadratic { to, .. } | lyon::path::Event::Cubic { to, .. } => {
                if let Some(contour) = contours.last_mut() {
                    contour.push((to.x, to.y));
                }
            }
            lyon::path::Event::End { .. } => {}
        }
    }
    contours
}

#[test]
fn test_path_split_open_path_at_shared_vertex() {
    let path = make_path("M 0 0 C 2 0 8 0 10 0 L 10 10 L 20 10");
    let (first, second) = path
        .split_at_nearest_vertex(&Point::new(10.0, 0.0), 0.1)
        .expect("vertex should split path");

    assert_eq!(vertices(&first), vec![vec![(0.0, 0.0), (10.0, 0.0)]]);
    assert_eq!(
        vertices(&second),
        vec![vec![(10.0, 0.0), (10.0, 10.0), (20.0, 10.0)]]
    );
    assert!(
        first
            .render()
            .iter()
            .any(|event| matches!(event, lyon::path::Event::Cubic { .. }))
    );
}

#[test]
fn test_path_split_preserves_other_svg_subpaths() {
    let path = make_path("M 0 0 L 10 0 L 20 0 M 30 0 L 40 0 L 50 0");
    let (first, second) = path
        .split_at_nearest_vertex(&Point::new(10.0, 0.0), 0.1)
        .expect("vertex should split path");

    assert_eq!(vertices(&first), vec![vec![(0.0, 0.0), (10.0, 0.0)]]);
    assert_eq!(
        vertices(&second),
        vec![
            vec![(10.0, 0.0), (20.0, 0.0)],
            vec![(30.0, 0.0), (40.0, 0.0), (50.0, 0.0)]
        ]
    );
}

#[test]
fn test_path_split_closed_path_uses_start_as_second_cut() {
    let path = make_path("M 0 0 L 10 0 L 10 10 L 0 10 Z");
    let (first, second) = path
        .split_at_nearest_vertex(&Point::new(10.0, 0.0), 0.1)
        .expect("vertex should split closed path");

    assert_eq!(vertices(&first), vec![vec![(0.0, 0.0), (10.0, 0.0)]]);
    assert_eq!(
        vertices(&second),
        vec![vec![(10.0, 0.0), (10.0, 10.0), (0.0, 10.0), (0.0, 0.0)]]
    );
    assert!(!first.closed);
    assert!(!second.closed);
}

#[test]
fn test_path_split_rejects_click_far_from_vertex() {
    let path = make_path("M 0 0 L 10 0 L 10 10");

    assert!(
        path.split_at_nearest_vertex(&Point::new(5.0, 0.0), 1.0)
            .is_none()
    );
}

#[test]
fn test_path_split_bakes_rotation_and_is_undoable() {
    let mut path = make_path("M 0 0 L 10 0 L 10 10 L 20 10");
    path.rotation = 90.0;
    let (mut state, id) = {
        let mut state = DesignerState::new();
        let id = state.add_shape_with_undo(Shape::Path(path));
        state.canvas.select_shape(id, false);
        state.clear_history();
        (state, id)
    };

    assert!(state.split_path_at_vertex(id, Point::new(15.0, 5.0), 0.1));
    assert_eq!(state.canvas.shape_count(), 2);

    let split_paths: Vec<_> = state
        .canvas
        .shapes()
        .filter_map(|obj| match &obj.shape {
            Shape::Path(path) => Some(path),
            _ => None,
        })
        .collect();
    assert_eq!(split_paths.len(), 2);
    assert!(split_paths.iter().all(|path| path.rotation.abs() < 1e-9));
    assert_eq!(state.canvas.selected_count(), 2);

    state.undo();
    assert!(state.canvas.get_shape(id).is_some());
    assert_eq!(state.canvas.shape_count(), 1);
    state.redo();
    assert_eq!(state.canvas.shape_count(), 2);
}

#[test]
fn test_path_join_reverses_cubic_and_preserves_other_contours() {
    let first = make_path("M 10 0 C 8 0 2 0 0 0 M 30 0 L 40 0");
    let second = make_path("M 20 0 L 10 0 M 50 0 L 60 0");
    let result = first
        .join_common_endpoints(&second)
        .expect("common start/end");

    assert_eq!(
        vertices(&result),
        vec![
            vec![(0.0, 0.0), (10.0, 0.0), (20.0, 0.0)],
            vec![(30.0, 0.0), (40.0, 0.0)],
            vec![(50.0, 0.0), (60.0, 0.0)]
        ]
    );
    assert!(result.render().iter().any(|event| matches!(
        event,
        lyon::path::Event::Cubic { ctrl1, ctrl2, .. }
            if ctrl1.x == 2.0 && ctrl2.x == 8.0
    )));
}

#[test]
fn test_path_join_rejects_nonmatching_or_closed_endpoints() {
    let first = make_path("M 0 0 L 10 0 L 20 0");
    let interior = make_path("M 10 0 L 10 10");
    let nearby = make_path("M 20.2 0 L 30 0");
    let closed = make_path("M 20 0 L 30 0 L 30 10 Z");
    assert!(matches!(
        first.join_common_endpoints(&interior),
        Err(PathJoinError::NoCommonEndpoint)
    ));
    assert!(matches!(
        first.join_common_endpoints(&nearby),
        Err(PathJoinError::NoCommonEndpoint)
    ));
    assert!(matches!(
        first.join_common_endpoints(&closed),
        Err(PathJoinError::NoCommonEndpoint)
    ));
}

#[test]
fn test_path_join_reverses_second_quadratic_and_uses_rotated_geometry() {
    let mut first = make_path("M 0 0 L 10 0");
    first.rotation = 90.0;
    let second = make_path("M 15 5 Q 10 5 5 5");
    let joined = first
        .join_common_endpoints(&second)
        .expect("rotated endpoint should meet the quadratic");

    assert_eq!(
        vertices(&joined),
        vec![vec![(5.0, -5.0), (5.0, 5.0), (15.0, 5.0)]]
    );
    assert!(joined.render().iter().any(|event| matches!(
        event,
        lyon::path::Event::Quadratic { ctrl, to, .. }
            if ctrl.x == 10.0 && ctrl.y == 5.0 && to.x == 15.0
    )));
}

#[test]
fn test_path_join_restores_closed_contour_after_split() {
    let path = make_path("M 0 0 L 10 0 L 10 10 L 0 10 Z");
    let (a, b) = path
        .split_at_nearest_vertex(&Point::new(10.0, 0.0), 0.1)
        .unwrap();
    let joined = a.join_common_endpoints(&b).unwrap();
    assert!(
        joined
            .render()
            .iter()
            .any(|event| matches!(event, lyon::path::Event::End { close: true, .. }))
    );
}

#[test]
fn test_path_join_checks_settings_and_undo_redo() {
    let mut state = DesignerState::new();
    let a = state.add_shape_with_undo(Shape::Path(make_path("M 0 0 L 10 0")));
    let b = state.add_shape_with_undo(Shape::Path(make_path("M 10 0 L 20 0")));
    state.canvas.select_shape(a, false);
    state.canvas.select_shape(b, true);
    state.clear_history();
    state.canvas.get_shape_mut(b).unwrap().step_down = 2.0;
    assert_eq!(
        state.join_paths((a, b)),
        Err(JoinPathError::IncompatibleSettings)
    );
    assert_eq!(state.canvas.shape_count(), 2);
    state.canvas.get_shape_mut(b).unwrap().step_down = state.canvas.get_shape(a).unwrap().step_down;
    assert!(state.join_paths((a, b)).is_ok());
    assert_eq!(state.canvas.shape_count(), 1);
    assert_eq!(state.canvas.selected_count(), 1);
    state.undo();
    assert_eq!(state.canvas.shape_count(), 2);
    assert!(state.canvas.get_shape(a).is_some());
    assert!(state.canvas.get_shape(b).is_some());
    state.redo();
    assert_eq!(state.canvas.shape_count(), 1);
}

#[test]
fn test_path_join_automatically_connects_all_matching_subpaths() {
    let first = make_path("M 0 0 L 10 0 M 20 0 L 30 0 M 100 0 L 110 0");
    let second = make_path("M 10 0 L 20 0 M 30 0 L 40 0 M 110 0 L 120 0");
    let joined = first.join_common_endpoints(&second).unwrap();
    assert_eq!(
        vertices(&joined),
        vec![
            vec![
                (0.0, 0.0),
                (10.0, 0.0),
                (20.0, 0.0),
                (30.0, 0.0),
                (40.0, 0.0)
            ],
            vec![(100.0, 0.0), (110.0, 0.0), (120.0, 0.0)]
        ]
    );
}

#[test]
fn test_path_join_uses_small_endpoint_tolerance_and_rejects_branches() {
    let first = make_path("M 0 0 L 10 0");
    let within = make_path("M 10.0999 0 L 20 0");
    let outside = make_path("M 10.1001 0 L 20 0");
    let branch = make_path("M 10 0 L 20 0 M 10 0 L 10 10");
    let joined = first.join_common_endpoints(&within).unwrap();
    assert_eq!(
        vertices(&joined),
        vec![vec![(0.0, 0.0), (10.0, 0.0), (20.0, 0.0)]]
    );
    assert!(matches!(
        first.join_common_endpoints(&outside),
        Err(PathJoinError::NoCommonEndpoint)
    ));
    assert!(matches!(
        first.join_common_endpoints(&branch),
        Err(PathJoinError::AmbiguousEndpoint)
    ));
}
