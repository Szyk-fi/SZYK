//! Fixed-capacity normalized modulation matrix, evaluated per sample.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Route {
    pub source: usize,
    pub destination: usize,
    pub depth: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RouteError {
    InvalidIndex,
    InvalidDepth,
    Duplicate,
    Full,
}

pub struct Matrix<const S: usize, const D: usize, const R: usize> {
    routes: [Option<Route>; R],
}

impl<const S: usize, const D: usize, const R: usize> Default for Matrix<S, D, R> {
    fn default() -> Self {
        Self { routes: [None; R] }
    }
}

impl<const S: usize, const D: usize, const R: usize> Matrix<S, D, R> {
    /// Configure outside the callback. A source/destination pair is unique.
    pub fn add(&mut self, route: Route) -> Result<(), RouteError> {
        if route.source >= S || route.destination >= D {
            return Err(RouteError::InvalidIndex);
        }
        if !(-1.0..=1.0).contains(&route.depth) {
            return Err(RouteError::InvalidDepth);
        }
        if self
            .routes
            .iter()
            .flatten()
            .any(|r| r.source == route.source && r.destination == route.destination)
        {
            return Err(RouteError::Duplicate);
        }
        let slot = self
            .routes
            .iter_mut()
            .find(|r| r.is_none())
            .ok_or(RouteError::Full)?;
        *slot = Some(route);
        Ok(())
    }

    pub fn remove(&mut self, source: usize, destination: usize) -> bool {
        if let Some(slot) = self
            .routes
            .iter_mut()
            .find(|r| r.is_some_and(|r| r.source == source && r.destination == destination))
        {
            *slot = None;
            true
        } else {
            false
        }
    }

    /// Base parameters are unipolar; sources are bipolar (unipolar sources
    /// may occupy only 0..1). Clamp after summing, never between routes.
    /// Invalid sources are neutral, invalid bases fall back to zero.
    pub fn evaluate(&self, sources: &[f32; S], base: &[f32; D]) -> [f32; D] {
        let mut sum = base.map(|v| f64::from(crate::finite_sample(v).clamp(0.0, 1.0)));
        for route in self.routes.iter().flatten() {
            if let (Some(source), Some(destination)) =
                (sources.get(route.source), sum.get_mut(route.destination))
            {
                *destination += f64::from(crate::finite_sample(*source).clamp(-1.0, 1.0))
                    * f64::from(route.depth);
            }
        }
        sum.map(|v| v.clamp(0.0, 1.0) as f32)
    }
}
