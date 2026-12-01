//! Zooming at the pointer keeps the world point under the pointer fixed on screen.

use gcodekit5_visualizer::visualizer::Camera3D;
use glam::{Vec3, Vec4};

fn to_ndc(camera: &Camera3D, point: Vec3) -> (f32, f32) {
    let clip = camera.get_projection_matrix() * camera.get_view_matrix() * point.extend(1.0);
    let clip: Vec4 = clip;
    (clip.x / clip.w, clip.y / clip.w)
}

fn assert_point_stays(mut camera: Camera3D, delta: f32) {
    camera.aspect_ratio = 1.6;
    camera.target = Vec3::new(10.0, 20.0, 0.0);
    let (ndc_x, ndc_y) = (0.6, -0.4);

    let half_height = camera.distance * (camera.fov.to_radians() / 2.0).tan();
    let (sin_yaw, cos_yaw) = camera.yaw.sin_cos();
    let (sin_pitch, cos_pitch) = camera.pitch.sin_cos();
    let forward = -Vec3::new(cos_pitch * cos_yaw, cos_pitch * sin_yaw, sin_pitch).normalize();
    let up_hint = if forward.cross(Vec3::Z).length_squared() < 0.001 {
        Vec3::Y
    } else {
        Vec3::Z
    };
    let right = forward.cross(up_hint).normalize();
    let up = right.cross(forward).normalize();
    let point = camera.target
        + right * (ndc_x * half_height * camera.aspect_ratio)
        + up * (ndc_y * half_height);

    let before = to_ndc(&camera, point);
    camera.zoom_at(delta, ndc_x, ndc_y);
    let after = to_ndc(&camera, point);

    assert!((before.0 - after.0).abs() < 1e-3, "{before:?} vs {after:?}");
    assert!((before.1 - after.1).abs() < 1e-3, "{before:?} vs {after:?}");
}

#[test]
fn test_camera_zoom_at_keeps_point_in_perspective_view() {
    assert_point_stays(Camera3D::default(), 20.0);
    assert_point_stays(Camera3D::default(), -20.0);
}

#[test]
fn test_camera_zoom_at_keeps_point_in_top_view() {
    let mut camera = Camera3D::default();
    camera.set_view(-90.0, 90.0);
    assert_point_stays(camera, 20.0);
}
