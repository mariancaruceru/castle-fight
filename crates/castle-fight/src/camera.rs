//! Configurable top-down strategy camera.
//!
//! The reference's survivors rig (`benilla-app/src/survivors/hero.rs`) uses a 45° perspective
//! projection, 61° locked pitch, 30 yd default distance and 1.5–70 yd zoom around a hero. Castle
//! Fight needs a wider strategy framing over two bases, so this rig keeps the same projection and
//! `WorldCamera` marker while exposing all framing parameters in [`CameraConfig`].

use benilla_world::view::{WorldCamera, CAM_FAR, CAM_FOVY, NEARCLIP_DEFAULT};
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::input::mouse::{AccumulatedMouseMotion, MouseWheel};
use bevy::prelude::*;
use bevy::render::view::Hdr;

/// Half-extents of the playable battlefield in yards. Panning is clamped to this box.
pub const ARENA_HALF: Vec2 = Vec2::new(80.0, 80.0);

/// Everything about the strategy camera that a player or a config file may tune.
#[derive(Resource, Clone, Debug)]
pub struct CameraConfig {
    pub fov_y: f32,
    pub near: f32,
    pub far: f32,
    /// Focus point on the ground plane.
    pub focus: Vec3,
    /// Elevation above the horizon in radians.
    pub pitch: f32,
    /// Azimuth around the focus in radians (0 looks along +Z).
    pub yaw: f32,
    /// Distance from the look pivot in yards.
    pub distance: f32,
    pub pitch_min: f32,
    pub pitch_max: f32,
    pub distance_min: f32,
    pub distance_max: f32,
    /// Ground pan speed in yards/second at unit zoom.
    pub pan_speed: f32,
    /// Wheel zoom factor per line notch.
    pub zoom_step: f32,
    /// Yaw rotation speed in radians/second for Q/E.
    pub yaw_speed: f32,
    /// Radians per raw mouse pixel while dragging with the right button.
    pub drag_rate: f32,
    /// Height of the look pivot above the ground.
    pub pivot_height: f32,
    /// Minimum clearance above the ground beneath the eye.
    pub ground_clearance: f32,
}

impl Default for CameraConfig {
    fn default() -> Self {
        let pitch = 58.0_f32.to_radians();
        Self {
            fov_y: CAM_FOVY,
            near: NEARCLIP_DEFAULT,
            far: CAM_FAR,
            focus: Vec3::ZERO,
            pitch,
            yaw: 0.0,
            distance: 95.0,
            pitch_min: 25.0_f32.to_radians(),
            pitch_max: 85.0_f32.to_radians(),
            distance_min: 25.0,
            distance_max: 180.0,
            pan_speed: 45.0,
            zoom_step: 0.12,
            yaw_speed: 1.2,
            drag_rate: 0.005,
            pivot_height: 1.4,
            ground_clearance: 0.6,
        }
    }
}

impl CameraConfig {
    /// Place the camera transform from the current focus, yaw, pitch and distance.
    pub fn eye_and_look(&self) -> (Vec3, Vec3) {
        let look = self.focus + Vec3::Y * self.pivot_height;
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        let mut eye = look + Vec3::new(cp * sy, sp, cp * cy) * self.distance;
        eye.y = eye.y.max(self.focus.y + self.ground_clearance);
        (eye, look)
    }
}

/// Spawn the world camera using the initial [`CameraConfig`].
pub fn spawn_camera(mut commands: Commands, config: Res<CameraConfig>) {
    let (eye, look) = config.eye_and_look();
    commands.spawn((
        Camera3d::default(),
        WorldCamera,
        Msaa::Sample4,
        Projection::from(PerspectiveProjection {
            fov: config.fov_y,
            near: config.near,
            far: config.far,
            ..default()
        }),
        Hdr,
        Tonemapping::None,
        Transform::from_translation(eye).looking_at(look, Vec3::Y),
    ));
}

/// WASD/arrows pan (camera-relative), Q/E rotate, right-drag orbit/tilt, wheel zoom.
pub fn drive_camera(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    mut wheel: MessageReader<MouseWheel>,
    mut config: ResMut<CameraConfig>,
    mut cams: Query<&mut Transform, With<WorldCamera>>,
) {
    let dt = time.delta_secs();
    let config = &mut *config;

    // Zoom is multiplicative, so each notch moves the same fraction by eye.
    for w in wheel.read() {
        let notches = match w.unit {
            bevy::input::mouse::MouseScrollUnit::Line => w.y,
            bevy::input::mouse::MouseScrollUnit::Pixel => w.y * 0.02,
        };
        let factor = (1.0 - config.zoom_step * notches).clamp(0.5, 1.5);
        config.distance =
            (config.distance * factor).clamp(config.distance_min, config.distance_max);
    }

    if keys.pressed(KeyCode::KeyQ) {
        config.yaw += config.yaw_speed * dt;
    }
    if keys.pressed(KeyCode::KeyE) {
        config.yaw -= config.yaw_speed * dt;
    }
    if mouse.pressed(MouseButton::Right) {
        config.yaw -= motion.delta.x * config.drag_rate;
        config.pitch = (config.pitch + motion.delta.y * config.drag_rate)
            .clamp(config.pitch_min, config.pitch_max);
    }

    let mut pan = Vec2::ZERO;
    if keys.any_pressed([KeyCode::KeyW, KeyCode::ArrowUp]) {
        pan.y -= 1.0;
    }
    if keys.any_pressed([KeyCode::KeyS, KeyCode::ArrowDown]) {
        pan.y += 1.0;
    }
    if keys.any_pressed([KeyCode::KeyA, KeyCode::ArrowLeft]) {
        pan.x -= 1.0;
    }
    if keys.any_pressed([KeyCode::KeyD, KeyCode::ArrowRight]) {
        pan.x += 1.0;
    }
    if pan != Vec2::ZERO {
        // Forward on screen depends on yaw; scale with distance for consistent screen speed.
        let (sy, cy) = config.yaw.sin_cos();
        let world = Vec2::new(pan.x * cy + pan.y * sy, pan.y * cy - pan.x * sy)
            * config.pan_speed
            * (config.distance / 95.0)
            * dt;
        config.focus.x = (config.focus.x + world.x).clamp(-ARENA_HALF.x, ARENA_HALF.x);
        config.focus.z = (config.focus.z + world.y).clamp(-ARENA_HALF.y, ARENA_HALF.y);
    }

    let (eye, look) = config.eye_and_look();
    let placed = Transform::from_translation(eye).looking_at(look, Vec3::Y);
    for mut transform in &mut cams {
        *transform = placed;
    }
}
