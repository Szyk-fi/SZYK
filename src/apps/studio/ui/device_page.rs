//! The DEVICE page of the CLIP view: the dials of the instrument the clip plays into, as the instrument
//! publishes them. Moving one steers the instrument's own dial (see `device.rs`); the LANE button of a dial opens
//! its automation lane in the editor.

use super::*;

/// Dials on screen at a time (36 px rows at a 38 px pitch).
pub const DEV_ROWS: usize = 5;
pub const DEV_Y: f32 = 120.0;
pub const DEV_SLIDER: R = (174.0, 0.0, 292.0, 36.0);

impl Ui {
    pub(super) fn dial_slide(&mut self, st: &mut Studio, n: usize, f: f32) {
        let (t, s) = st.sel;
        let rows = st.dev_rows(t, s);
        if let Some(r) = rows.get(n) {
            self.dev_sel = n;
            st.set_dial(t, s, &r.label, f);
        }
    }

    pub(super) fn dev_select(&mut self, st: &Studio, n: usize) {
        let (t, s) = st.sel;
        let count = st.dev_rows(t, s).len();
        if count == 0 {
            return;
        }
        self.dev_sel = n.min(count - 1);
        self.dev_show(count);
    }

    /// Scrolls the list so the selected dial is on screen.
    fn dev_show(&mut self, count: usize) {
        if self.dev_sel < self.dev_top {
            self.dev_top = self.dev_sel;
        } else if self.dev_sel >= self.dev_top + DEV_ROWS {
            self.dev_top = self.dev_sel + 1 - DEV_ROWS;
        }
        self.dev_top = self.dev_top.min(count.saturating_sub(DEV_ROWS));
    }

    pub(super) fn dev_dial(&mut self, st: &mut Studio, d: i32) {
        let (t, s) = st.sel;
        st.nudge_dial(t, s, self.dev_sel, d);
    }

    pub(super) fn dev_scroll(&mut self, st: &Studio, d: i32) {
        let (t, s) = st.sel;
        let count = st.dev_rows(t, s).len();
        self.dev_top = (self.dev_top as i32 + d * (DEV_ROWS as i32 - 1)).clamp(0, count.saturating_sub(DEV_ROWS) as i32) as usize;
    }

    pub(super) fn dial_lane(&mut self, st: &mut Studio, n: usize) {
        let (t, s) = st.sel;
        let rows = st.dev_rows(t, s);
        if let Some(r) = rows.get(n) {
            st.auto_id = LaneId::device(&r.label);
            self.lane_ed.sel = None;
            self.lane_ed.cursor = 0.0;
            self.set_clip_page(st, ClipPage::Auto);
        }
    }

    /// D-pad on the DEVICE page: up and down pick the dial, left and right move it.
    pub fn dev_nav(&mut self, st: &mut Studio, dx: i32, dy: i32) {
        let (t, s) = st.sel;
        let count = st.dev_rows(t, s).len();
        if count == 0 {
            st.status = "This clip's instrument has published no dials. Pick one with + / -".into();
            return;
        }
        if dy != 0 {
            self.dev_sel = (self.dev_sel as i32 + dy.signum()).clamp(0, count as i32 - 1) as usize;
            self.dev_show(count);
        }
        if dx != 0 {
            self.dev_dial(st, dx.signum());
        }
    }
}
