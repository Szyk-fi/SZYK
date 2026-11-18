//! Zone-grid readings from the two ams OSRAM TMF8828 multizone time-of-flight sensors: the data type that travels the
//! input path (`Input::zones`, filled by `ControllerState::set_zones` on the device, by `zone_sim` in the simulator), the
//! geometry of a grid (which angles each zone looks at) and the step from a distance to a point in the device's space.
//!
//! The TMF8828 measures a whole grid itself (3x3, 4x4, 3x6, or 8x8 as four interleaved 4x4 captures) and reports one or
//! two distances per zone with a confidence, so the firmware needs NO ROI scanning: it needs a driver (download the
//! sensor's firmware at boot, start measuring, read the results over I2C) that calls `set_zones` with each frame.
//! **That driver does not exist yet.** Today's firmware gives one closeness number per sensor (`Input::hands`), and this
//! file is the contract the driver has to meet. The simulator's sensor model (`zone_sim`) fills it with clearly
//! labelled model data until then.
//!
//! Sources for every figure: `docs/DEPTH_IMAGING.md` (ams OSRAM TMF8820/21/28 datasheet DS000693 v5-00 and the optical
//! design guide PD001042).

/// The two sensors sit this far apart (one each side of the screen; the owner's figure, not measured).
pub const BASELINE_CM: f32 = 16.0;
/// Below this a target is not measured (datasheet 1.1: minimum distance 10 mm).
pub const MIN_RANGE_MM: u16 = 10;
/// Most columns and rows of a grid (8 x 8).
pub const MAX_COLS: usize = 8;
pub const MAX_ROWS: usize = 8;
pub const MAX_ZONES: usize = MAX_COLS * MAX_ROWS;
/// The default measurement period (datasheet 8.5.1): a frame is never faster than this.
pub const MIN_FRAME_MS: f32 = 33.0;
/// The datasheet's own limit for the 8 x 8 mode: 15 Hz at 125k pulses (datasheet 1).
pub const MIN_FRAME_MS_8X8: f32 = 1000.0 / 15.0;

/// What a zone's number means. The part reports a confidence, not ST-style status codes; these are ours.
pub mod status {
    /// A distance with enough confidence.
    pub const VALID: u8 = 0;
    /// A distance, but with low confidence (the noise is large).
    pub const SIGMA_FAIL: u8 = 1;
    /// Nothing came back: no object in range or too dark an object.
    pub const SIGNAL_FAIL: u8 = 2;
    /// The zone was not measured (yet).
    pub const NONE: u8 = 255;
}

/// Where a reading came from. The screen shows it: model data must never be mistaken for sensor data.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ZoneSource {
    /// A real sensor, through the firmware's TMF8828 driver.
    Hardware,
    /// The simulator's sensor model (`zone_sim`).
    #[default]
    Model,
}

/// The sensor's range setting: the default long range (up to 5 m, +-3 %) or the short range mode (up to 1 m, +-2 % and
/// better near, about half the maximum range; datasheet 7.4.5).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum DistMode {
    Long,
    #[default]
    Short,
}
impl DistMode {
    pub const ALL: [DistMode; 2] = [DistMode::Long, DistMode::Short];
    pub fn from_index(i: i32) -> DistMode {
        Self::ALL[(i.max(0) as usize).min(1)]
    }
    pub fn label(self) -> &'static str {
        ["LONG", "SHORT"][self as usize]
    }
    /// The maximum range relative to long range.
    pub fn range_factor(self) -> f32 {
        [1.0, 0.5][self as usize]
    }
}

/// The measurement lengths the model offers, in thousands of laser pulses per zone capture (datasheet 7.4.2: 50k to 4M;
/// 550k is the default).
pub const ITERS_K: [u16; 5] = [50, 125, 250, 550, 1000];

/// The zone grids of the TMF8828.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Grid {
    G3x3,
    G4x4,
    G3x6,
    #[default]
    G8x8,
}
impl Grid {
    pub const ALL: [Grid; 4] = [Grid::G3x3, Grid::G4x4, Grid::G3x6, Grid::G8x8];
    pub fn from_index(i: i32) -> Grid {
        Self::ALL[(i.max(0) as usize).min(3)]
    }
    pub fn index(self) -> usize {
        self as usize
    }
    pub fn label(self) -> &'static str {
        ["3x3", "4x4", "3x6", "8x8"][self as usize]
    }
    pub fn cols(self) -> usize {
        [3, 4, 6, 8][self as usize]
    }
    pub fn rows(self) -> usize {
        [3, 4, 3, 8][self as usize]
    }
    pub fn zones(self) -> usize {
        self.cols() * self.rows()
    }
    /// Field of view across the columns, degrees (datasheet 7.5.2: 3x3 33 x 32, 4x4 and 8x8 41 x 52, 3x6 33 x 60). Which
    /// of the two numbers lies along the line between the sensors depends on how the part is turned on the board; the
    /// model puts the longer one along it (an assumption, `docs/DEPTH_IMAGING.md`).
    pub fn fov_x_deg(self) -> f32 {
        [33.0, 52.0, 60.0, 52.0][self as usize]
    }
    pub fn fov_y_deg(self) -> f32 {
        [32.0, 41.0, 33.0, 41.0][self as usize]
    }
    /// Captures that make up one frame: the 8 x 8 mode is four interleaved 4 x 4 captures (datasheet 8.4.1).
    pub fn sub_captures(self) -> usize {
        if self == Grid::G8x8 {
            4
        } else {
            1
        }
    }
    /// How much longer a frame takes than a 3x3 one at the same pulse count (datasheet 7.4.4: 6.1, 13 and 26 ms at 50k).
    pub fn period_mult(self) -> f32 {
        [1.0, 2.0, 2.0, 4.0][self as usize]
    }
    /// How far a grey (18 %) target in the middle is still measured in a dark room, mm, at 550k pulses in long range
    /// (datasheet fig. 34 to 38: 3x3 5000; 8x8 2000 at 350 lux; 4x4 and 3x6 are estimates between the two).
    pub fn grey_reach_mm(self) -> f32 {
        [5000.0, 3200.0, 3200.0, 2000.0][self as usize]
    }
    /// Time to measure one frame in ms: the fit of the datasheet's table (6.1 ms at 50k and 32.2 ms at 550k for 3x3, twice
    /// that for 4x4 and 3x6, four times for 8x8), never faster than the 33 ms default period (the 8x8 mode never faster than
    /// 15 Hz).
    pub fn frame_ms(self, iters_k: u16) -> f32 {
        let base = 3.5 + 0.0522 * iters_k as f32;
        let floor = if self == Grid::G8x8 { MIN_FRAME_MS_8X8 } else { MIN_FRAME_MS };
        (base * self.period_mult()).max(floor)
    }
    pub fn rate_hz(self, iters_k: u16) -> f32 {
        1000.0 / self.frame_ms(iters_k)
    }
}

/// The angles of a grid's zones, from the sensor's optical axis.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Layout {
    pub grid: Grid,
}
impl Layout {
    pub fn new(grid: Grid) -> Layout {
        Layout { grid }
    }
    pub fn cols(&self) -> usize {
        self.grid.cols()
    }
    pub fn rows(&self) -> usize {
        self.grid.rows()
    }
    pub fn zones(&self) -> usize {
        self.grid.zones()
    }
    /// Angle of grid column `i` from the optical axis, degrees, positive to the right.
    pub fn angle_x(&self, i: usize) -> f32 {
        ((i.min(self.cols() - 1) as f32 + 0.5) / self.cols() as f32 - 0.5) * self.grid.fov_x_deg()
    }
    /// Angle of grid row `j` (0 = top) from the optical axis, degrees, positive up (away from the player).
    pub fn angle_y(&self, j: usize) -> f32 {
        (0.5 - (j.min(self.rows() - 1) as f32 + 0.5) / self.rows() as f32) * self.grid.fov_y_deg()
    }
    /// Half the width and height of one zone, degrees.
    pub fn half_x(&self) -> f32 {
        self.grid.fov_x_deg() / self.cols() as f32 / 2.0
    }
    pub fn half_y(&self) -> f32 {
        self.grid.fov_y_deg() / self.rows() as f32 / 2.0
    }
    /// How wide one zone is at distance `d_cm`, in cm.
    pub fn footprint_cm(&self, d_cm: f32) -> f32 {
        2.0 * d_cm * self.half_x().to_radians().tan()
    }
    /// The zone's column and row from its index (row-major from the top left).
    pub fn cell(&self, k: usize) -> (usize, usize) {
        (k % self.cols(), k / self.cols())
    }
    /// Which capture of a frame measures zone `k` (0 for every grid but 8 x 8, where the four captures are the four
    /// interleaved 4 x 4 grids: an assumption about the part's layout).
    pub fn capture_of(&self, k: usize) -> usize {
        if self.grid == Grid::G8x8 {
            let (i, j) = self.cell(k);
            (i % 2) + 2 * (j % 2)
        } else {
            0
        }
    }
}

/// One frame of one sensor: a grid of ranges, `cols x rows` zones row-major from the top left.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ZoneReading {
    pub source: ZoneSource,
    pub grid: Grid,
    pub mode: DistMode,
    /// Thousands of laser pulses per capture (accuracy against speed).
    pub iters_k: u16,
    /// How long the whole frame took, ms (the reading is this old at its oldest zone).
    pub frame_ms: u16,
    /// Counts completed frames. A reading whose `seq` stops changing is a sensor that has stopped.
    pub seq: u32,
    pub dist_mm: [u16; MAX_ZONES],
    /// `status`: only `VALID` zones are measurements.
    pub status: [u8; MAX_ZONES],
    /// The part's confidence per zone, 0..255 (SNR based).
    pub conf: [u8; MAX_ZONES],
}

impl Default for ZoneReading {
    fn default() -> Self {
        ZoneReading { source: ZoneSource::Model, grid: Grid::G3x3, mode: DistMode::Short, iters_k: 0, frame_ms: 0, seq: 0, dist_mm: [0; MAX_ZONES], status: [status::NONE; MAX_ZONES], conf: [0; MAX_ZONES] }
    }
}

impl ZoneReading {
    /// A reading of `grid`, nothing measured yet.
    pub fn blank(source: ZoneSource, grid: Grid, mode: DistMode, iters_k: u16) -> ZoneReading {
        ZoneReading { source, grid, mode, iters_k, frame_ms: grid.frame_ms(iters_k).round() as u16, ..Default::default() }
    }
    /// Whether this is a reading the rest of the code may index: a hardware driver that gives rubbish must not crash a
    /// view. Anything else counts as "no sensor".
    pub fn is_sane(&self) -> bool {
        self.frame_ms > 0 || self.source == ZoneSource::Model
    }
    pub fn layout(&self) -> Layout {
        Layout::new(self.grid)
    }
    pub fn zones(&self) -> usize {
        self.grid.zones()
    }
    pub fn cols(&self) -> usize {
        self.grid.cols()
    }
    pub fn rows(&self) -> usize {
        self.grid.rows()
    }
    /// A zone that holds a measurement (status valid and a distance that is not zero).
    pub fn valid(&self, k: usize) -> bool {
        k < self.zones() && self.status[k] == status::VALID && self.dist_mm[k] > 0
    }
    pub fn valid_count(&self) -> usize {
        (0..self.zones()).filter(|k| self.valid(*k)).count()
    }
}

/// The point in the device's space (cm; x to the right, y away from the player along the screen, z up out of the
/// device face, origin at the middle between the sensors) that zone `k` of `side` (0 = left sensor, 1 = right) ranged,
/// given the distance. The sensor reports the length along its ray, so the point is on the ray, not straight above.
pub fn zone_point(side: usize, layout: &Layout, k: usize, dist_mm: f32) -> [f32; 3] {
    let (i, j) = layout.cell(k);
    let (ax, ay) = (layout.angle_x(i).to_radians().tan(), layout.angle_y(j).to_radians().tan());
    let len = (1.0 + ax * ax + ay * ay).sqrt();
    let d = dist_mm / 10.0;
    let sx = if side == 0 { -BASELINE_CM / 2.0 } else { BASELINE_CM / 2.0 };
    [sx + d * ax / len, d * ay / len, d / len]
}

/// The height above the device at which the two sensors' fields of view start to overlap (the half-width of one field
/// equals half the baseline) for a grid. Below this each sensor sees its own patch.
pub fn overlap_height_cm(grid: Grid) -> f32 {
    (BASELINE_CM / 2.0) / (grid.fov_x_deg() / 2.0).to_radians().tan()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_four_grids_have_the_datasheet_zone_counts() {
        assert_eq!(Grid::G3x3.zones(), 9);
        assert_eq!(Grid::G4x4.zones(), 16);
        assert_eq!(Grid::G3x6.zones(), 18);
        assert_eq!(Grid::G8x8.zones(), 64);
        assert_eq!(MAX_ZONES, 64);
        assert_eq!(Grid::G8x8.sub_captures(), 4);
    }

    #[test]
    fn the_zone_angles_are_symmetric_and_sit_inside_the_field() {
        for g in Grid::ALL {
            let l = Layout::new(g);
            assert!((l.angle_x(0) + l.angle_x(l.cols() - 1)).abs() < 1e-4, "left and right mirror ({g:?})");
            assert!((l.angle_y(0) + l.angle_y(l.rows() - 1)).abs() < 1e-4);
            assert!(l.angle_x(l.cols() - 1) + l.half_x() <= g.fov_x_deg() / 2.0 + 1e-3, "inside the field");
            assert!(l.angle_y(0) + l.half_y() <= g.fov_y_deg() / 2.0 + 1e-3);
        }
    }

    #[test]
    fn the_frame_times_follow_the_datasheet_table() {
        // 3x3: 6.1 ms at 50k and 32.2 ms at 550k; 4x4 and 3x6 twice that; 8x8 four times (datasheet 7.4.4)
        let raw = |g: Grid, k: u16| (3.5 + 0.0522 * k as f32) * g.period_mult();
        assert!((raw(Grid::G3x3, 50) - 6.1).abs() < 0.2, "{}", raw(Grid::G3x3, 50));
        assert!((raw(Grid::G3x3, 550) - 32.2).abs() < 0.5);
        assert!((raw(Grid::G4x4, 550) - 64.4).abs() < 1.0, "table says 65");
        assert!((raw(Grid::G8x8, 550) - 128.8).abs() < 2.0, "table says 129");
        assert!((Grid::G3x3.rate_hz(550) - 30.0).abs() < 1.0, "3x3 is 30 Hz at the default");
        assert!((Grid::G4x4.rate_hz(550) - 15.0).abs() < 0.8, "the table says 65 ms");
        assert!(Grid::G8x8.rate_hz(125) <= 15.01, "8x8 never beats 15 Hz");
        assert!(Grid::G8x8.rate_hz(550) < 8.0);
        assert!(Grid::G3x3.rate_hz(50) <= 30.5, "never faster than the 33 ms period");
    }

    #[test]
    fn a_zone_point_is_on_its_ray_and_on_its_sensors_side() {
        let l = Layout::new(Grid::G3x3);
        let centre = zone_point(0, &l, 4, 250.0);
        assert!((centre[0] + BASELINE_CM / 2.0).abs() < 1e-3 && centre[1].abs() < 1e-3, "the middle zone looks straight up");
        assert!((centre[2] - 25.0).abs() < 1e-3);
        let corner = zone_point(1, &l, 2, 250.0);
        let len = (corner[0] - BASELINE_CM / 2.0).powi(2) + corner[1].powi(2) + corner[2].powi(2);
        assert!((len.sqrt() - 25.0).abs() < 1e-3, "the distance is along the ray");
        assert!(corner[0] > BASELINE_CM / 2.0 && corner[1] > 0.0, "top right zone looks up and to the right");
    }

    #[test]
    fn the_two_fields_overlap_much_lower_than_the_old_sensors_did() {
        // 8x8: half the baseline over tan(26 degrees) = 16 cm; the single-zone VL53L1CX needed 48 cm
        let h = overlap_height_cm(Grid::G8x8);
        assert!((15.0..18.0).contains(&h), "{h}");
        assert!(overlap_height_cm(Grid::G3x3) > overlap_height_cm(Grid::G3x6), "a wider field overlaps lower");
    }

    #[test]
    fn the_eight_by_eight_captures_interleave_four_by_four_grids() {
        let l = Layout::new(Grid::G8x8);
        let mut n = [0usize; 4];
        for k in 0..64 {
            n[l.capture_of(k)] += 1;
        }
        assert_eq!(n, [16, 16, 16, 16]);
        assert_eq!(Layout::new(Grid::G4x4).capture_of(5), 0);
    }

    #[test]
    fn rubbish_from_a_driver_is_not_sane_and_empty_counts_nothing() {
        let r = ZoneReading::blank(ZoneSource::Hardware, Grid::G4x4, DistMode::Short, 550);
        assert!(r.is_sane());
        let mut bad = r;
        bad.frame_ms = 0;
        assert!(!bad.is_sane(), "a hardware reading with no frame time is rubbish");
        assert_eq!(ZoneReading::default().valid_count(), 0);
    }
}
