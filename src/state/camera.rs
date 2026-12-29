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
    /// Low-order residual for `position` (hi + lo). Used by the 2D shader to
    /// keep the complex-plane centre precise past the f32 zoom floor. Old
    /// project files without this field load with zero residuals.
    #[serde(default)]
    pub position_lo: [f32; 3],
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
            position_lo: [0.0; 3],
            yaw_deg: 0.0,
            pitch_deg: -4.0,
            roll_deg: 0.0,
            fov_deg: 62.0,
            focus_distance: 4.0,
        }
    }
}

impl CameraPose {
    /// Double-float complex-plane centre (x, y) as hi + lo pairs.
    pub fn center_2d(&self) -> (crate::fractal::DoubleFloat, crate::fractal::DoubleFloat) {
        let axis = |hi: f32, lo: f32| {
            if hi.is_finite() && lo.is_finite() {
                crate::fractal::DoubleFloat { hi, lo }
            } else {
                crate::fractal::DoubleFloat::from_f32(0.0)
            }
        };
        (
            axis(self.position[0], self.position_lo[0]),
            axis(self.position[1], self.position_lo[1]),
        )
    }

    /// Store a double-float complex-plane centre, normalising and clamping it.
    pub fn set_center_2d(
        &mut self,
        x: crate::fractal::DoubleFloat,
        y: crate::fractal::DoubleFloat,
    ) {
        let clean = |v: crate::fractal::DoubleFloat| {
            let mut v = if v.hi.is_finite() && v.lo.is_finite() {
                v
            } else {
                crate::fractal::DoubleFloat::from_f32(0.0)
            };
            if v.hi.abs() > 1.0e5 {
                v = crate::fractal::DoubleFloat::from_f32(v.hi.clamp(-1.0e5, 1.0e5));
            }
            v
        };
        let x = clean(x);
        let y = clean(y);
        self.position[0] = x.hi;
        self.position_lo[0] = x.lo;
        self.position[1] = y.hi;
        self.position_lo[1] = y.lo;
        self.position_lo[2] = 0.0;
    }

    /// Set the 2D centre from f64 coordinates, keeping the full hi + lo split.
    pub fn set_center_2d_f64(&mut self, x: f64, y: f64) {
        if !x.is_finite() || !y.is_finite() {
            return;
        }
        self.set_center_2d(
            crate::fractal::DoubleFloat::from_f64(x),
            crate::fractal::DoubleFloat::from_f64(y),
        );
    }

    /// Pan the 2D complex-plane centre by an f32 offset without losing the
    /// centre's low-order bits.
    pub fn pan_2d(&mut self, dx: f32, dy: f32) {
        if !dx.is_finite() || !dy.is_finite() {
            return;
        }
        let (x, y) = self.center_2d();
        let x = x.add(crate::fractal::DoubleFloat::from_f32(dx));
        let y = y.add(crate::fractal::DoubleFloat::from_f32(dy));
        self.set_center_2d(x, y);
    }

    pub fn sanitize(&mut self) {
        for i in 0..3 {
            if !self.position[i].is_finite() {
                self.position[i] = 0.0;
                self.position_lo[i] = 0.0;
            } else {
                let clamped = self.position[i].clamp(-1.0e5, 1.0e5);
                if clamped != self.position[i] {
                    self.position[i] = clamped;
                    self.position_lo[i] = 0.0;
                }
            }
            if !self.position_lo[i].is_finite() {
                self.position_lo[i] = 0.0;
            }
            if i == 2 {
                self.position_lo[i] = 0.0;
            }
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
