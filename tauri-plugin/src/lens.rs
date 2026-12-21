const DIAMETERS: [u32; 11] = [120, 150, 180, 210, 240, 270, 300, 330, 360, 390, 420];
const SQUARE_SIZES: std::ops::RangeInclusive<u32> = 10..=40;
const SQUARE_STEP: i32 = 2;

/// The magnifier's size and how large each sampled pixel is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Lens {
    pub diameter: u32,
    pub square_size: u32,
}

impl Default for Lens {
    fn default() -> Self {
        Lens {
            diameter: 180,
            square_size: 20,
        }
    }
}

impl Lens {
    /// Squares across the circle, odd so there is a center pixel.
    pub fn grid_size(self) -> usize {
        let fit = (self.diameter as f64 / self.square_size as f64).round() as usize;
        fit | 1
    }

    /// The sampled grid keeps two extra squares per side, so a zoom has
    /// pixels to show before the sampler catches up.
    pub fn sampled_grid_size(self) -> usize {
        self.grid_size() + 4
    }

    pub fn zoom_diameter(&mut self, delta: i32) {
        let next = if delta > 0 {
            DIAMETERS.iter().find(|&&d| d > self.diameter)
        } else if delta < 0 {
            DIAMETERS.iter().rev().find(|&&d| d < self.diameter)
        } else {
            None
        };
        self.diameter = next.copied().unwrap_or(self.diameter);
    }

    pub fn zoom_density(&mut self, delta: i32) {
        let size = self.square_size as i32 + delta * SQUARE_STEP;
        self.square_size = (size.max(0) as u32).clamp(*SQUARE_SIZES.start(), *SQUARE_SIZES.end());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lens(diameter: u32, square_size: u32) -> Lens {
        Lens {
            diameter,
            square_size,
        }
    }

    #[test]
    fn grid_rounds_the_squares_that_fit_up_to_an_odd_count() {
        assert_eq!(lens(180, 20).grid_size(), 9);
        assert_eq!(lens(180, 10).grid_size(), 19);
        assert_eq!(lens(120, 40).grid_size(), 3);
        assert_eq!(lens(150, 20).grid_size(), 9);
        assert_eq!(lens(420, 10).grid_size(), 43);
    }

    #[test]
    fn sampled_grid_adds_two_squares_per_side() {
        assert_eq!(lens(180, 20).sampled_grid_size(), 13);
    }

    #[test]
    fn diameter_steps_through_the_listed_sizes_and_stops_at_the_ends() {
        let mut current = lens(180, 20);
        current.zoom_diameter(1);
        assert_eq!(current.diameter, 210);
        current.zoom_diameter(-1);
        current.zoom_diameter(-1);
        assert_eq!(current.diameter, 150);

        let mut largest = lens(420, 20);
        largest.zoom_diameter(1);
        assert_eq!(largest.diameter, 420);

        let mut smallest = lens(120, 20);
        smallest.zoom_diameter(-1);
        assert_eq!(smallest.diameter, 120);
    }

    #[test]
    fn density_moves_two_pixels_per_step_within_bounds() {
        let mut current = lens(180, 20);
        current.zoom_density(1);
        assert_eq!(current.square_size, 22);
        current.zoom_density(-20);
        assert_eq!(current.square_size, 10);
        current.zoom_density(50);
        assert_eq!(current.square_size, 40);
    }
}
