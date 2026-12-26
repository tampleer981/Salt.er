//! A scroll position that glides to its target.

/// The scroll state of one list or page.
#[derive(Debug, Default)]
pub struct Scroll {
    offset: f32,
    target: f32,
    /// The content's length beyond the viewport.
    max: f32,
    viewport: f32,
    /// Pixels per second while a flick decays.
    velocity: f32,
}

/// How quickly the offset closes in on the target; higher is snappier.
const GLIDE: f32 = 20.0;
const FRICTION: f32 = 3.5;

impl Scroll {
    /// The current offset.
    pub fn offset(&self) -> f32 {
        self.offset
    }

    /// The largest offset.
    pub fn max(&self) -> f32 {
        self.max
    }

    /// The visible length.
    pub fn viewport(&self) -> f32 {
        self.viewport
    }

    /// Sets the lengths of the viewport and the content, keeping the offset valid.
    pub fn layout(&mut self, viewport: f32, extent: f32) {
        self.viewport = viewport;
        self.max = (extent - viewport).max(0.0);
        self.offset = self.offset.clamp(0.0, self.max);
        self.target = self.target.clamp(0.0, self.max);
    }

    /// Goes to the start at once.
    pub fn reset(&mut self) {
        (self.offset, self.target, self.velocity) = (0.0, 0.0, 0.0);
    }

    /// Scrolls by `delta`, gliding there or at once.
    pub fn by(&mut self, delta: f32, glide: bool) {
        self.velocity = 0.0;
        self.to(self.target + delta, glide);
    }

    /// Scrolls to `offset`, gliding there or at once.
    pub fn to(&mut self, offset: f32, glide: bool) {
        self.target = offset.clamp(0.0, self.max);
        if !glide {
            self.offset = self.target;
        }
    }

    /// Keeps moving at `velocity` pixels per second and slows down.
    pub fn flick(&mut self, velocity: f32) {
        self.velocity = if velocity.abs() > 60.0 { velocity } else { 0.0 };
    }

    /// Scrolls as little as needed to show `start..end` of the content.
    pub fn reveal(&mut self, start: f32, end: f32, glide: bool) {
        if start < self.target {
            self.to(start, glide);
        } else if end > self.target + self.viewport {
            self.to(end - self.viewport, glide);
        }
    }

    /// Advances the movement by `dt` seconds. Returns whether it is still moving.
    pub fn step(&mut self, dt: f32) -> bool {
        if self.velocity != 0.0 {
            self.to(self.offset + self.velocity * dt, false);
            self.velocity *= (-FRICTION * dt).exp();
            if self.velocity.abs() < 20.0 || self.offset <= 0.0 || self.offset >= self.max {
                self.velocity = 0.0;
            }
        }
        let rest = self.target - self.offset;
        if rest.abs() < 0.5 {
            self.offset = self.target;
        } else {
            self.offset += rest * (1.0 - (-GLIDE * dt).exp());
        }
        self.offset != self.target || self.velocity != 0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scroll() -> Scroll {
        let mut s = Scroll::default();
        s.layout(100.0, 500.0);
        s
    }

    #[test]
    fn stays_in_range() {
        let mut s = scroll();
        s.by(-50.0, false);
        assert_eq!(s.offset(), 0.0);
        s.by(9000.0, false);
        assert_eq!(s.offset(), 400.0);
        s.layout(100.0, 150.0);
        assert_eq!(s.offset(), 50.0);
        s.layout(100.0, 50.0);
        assert_eq!((s.offset(), s.max()), (0.0, 0.0));
    }

    #[test]
    fn glides_to_the_target() {
        let mut s = scroll();
        s.by(100.0, true);
        assert_eq!(s.offset(), 0.0);
        assert!(s.step(0.016) && s.offset() > 0.0 && s.offset() < 100.0);
        s.by(100.0, true);
        let steps = (0..200).take_while(|_| s.step(0.016)).count();
        assert!(steps < 60, "{steps}");
        assert_eq!(s.offset(), 200.0);
    }

    #[test]
    fn a_flick_slows_down() {
        let mut s = scroll();
        s.flick(500.0);
        let steps = (0..1000).take_while(|_| s.step(0.016)).count();
        assert!((10..200).contains(&steps) && s.offset() > 100.0);
        s.flick(10.0);
        assert!(!s.step(0.016));
    }

    #[test]
    fn reveals_with_the_least_movement() {
        let mut s = scroll();
        s.reveal(150.0, 180.0, false);
        assert_eq!(s.offset(), 80.0);
        s.reveal(90.0, 120.0, false);
        assert_eq!(s.offset(), 80.0);
        s.reveal(10.0, 40.0, false);
        assert_eq!(s.offset(), 10.0);
    }
}
