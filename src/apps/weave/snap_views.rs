//! Weave's 320 x 240 screen (milestone 4 fills this in) and the choice between the two layouts.

use super::ui::*;
use super::WeaveApp;
use crate::app::DawExtra;

impl WeaveApp {
    pub fn extra(&mut self) -> DawExtra {
        let f = self.frame();
        self.widgets = f.widgets;
        DawExtra { cells: f.cells, w: W, h: H }
    }
}
