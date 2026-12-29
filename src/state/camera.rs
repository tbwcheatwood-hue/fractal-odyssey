//! Camera pose and bookmark contracts.

use super::document::now_ms;
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Camera
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CameraPose {
    /// World position. In the 2D gallery, XY is the complex-plane center.
    pub position: [f32; 3],
    pub yaw_deg: f32,
    pub pitch_deg: f32,
    pub roll_deg: f32,
    pub fov_deg: f32,
    /// Distance used by depth of field when aperture > 0.
    pub focus_distance: f32,
}

impl Default for CameraPose {
    fn default() -> Self {
        Self {
            position: [0.0, 0.4, 4.2],
            yaw_deg: 0.0,
            pitch_deg: -4.0,
            roll_deg: 0.0,
            fov_deg: 62.0,
            focus_distance: 4.0,
        }
    }
}

impl CameraPose {
    pub fn sanitize(&mut self) {
        for v in &mut self.position {
            if !v.is_finite() {
                *v = 0.0;
            }
            *v = v.clamp(-1.0e5, 1.0e5);
        }
        self.yaw_deg = if self.yaw_deg.is_finite() {
            self.yaw_deg
        } else {
            0.0
        };
        self.pitch_deg = if self.pitch_deg.is_finite() {
            self.pitch_deg.clamp(-89.0, 89.0)
        } else {
            0.0
        };
        self.roll_deg = if self.roll_deg.is_finite() {
            self.roll_deg.clamp(-180.0, 180.0)
        } else {
            0.0
        };
        self.fov_deg = if self.fov_deg.is_finite() {
            self.fov_deg.clamp(20.0, 110.0)
        } else {
            62.0
        };
        self.focus_distance = if self.focus_distance.is_finite() {
            self.focus_distance.clamp(0.05, 100.0)
        } else {
            4.0
        };
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bookmark {
    pub id: String,
    pub world_id: String,
    pub name: String,
    pub created_ms: u64,
    pub pose: CameraPose,
}

impl Default for Bookmark {
    fn default() -> Self {
        Self {
            id: "bookmark".into(),
            world_id: String::new(),
            name: "Saved position".into(),
            created_ms: now_ms(),
            pose: CameraPose::default(),
        }
    }
}
