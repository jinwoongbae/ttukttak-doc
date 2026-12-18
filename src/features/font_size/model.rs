//! 글자 크기: the usual sizes, and a step up or down from one.

/// The sizes the list offers and the 크게/작게 buttons step through.
pub const SIZES: [f32; 15] = [8.0, 9.0, 10.0, 11.0, 12.0, 14.0, 16.0, 18.0, 20.0, 24.0, 28.0, 32.0, 36.0, 48.0, 72.0];

/// The size after `cur`, up or down: by one point, or to the next usual size.
pub fn step(cur: f32, up: bool, by_point: bool) -> f32 {
    if by_point {
        if up { cur + 1.0 } else { (cur - 1.0).max(1.0) }
    } else if up {
        SIZES.iter().copied().find(|v| *v > cur + 0.05).unwrap_or(cur + 10.0)
    } else {
        SIZES.iter().rev().copied().find(|v| *v < cur - 0.05).unwrap_or((cur - 1.0).max(1.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_go_to_the_next_usual_size() {
        assert_eq!(step(10.0, true, false), 11.0);
        assert_eq!(step(10.5, true, false), 11.0);
        assert_eq!(step(72.0, true, false), 82.0);
        assert_eq!(step(8.0, false, false), 7.0);
        assert_eq!(step(10.0, true, true), 11.0);
        assert_eq!(step(1.0, false, true), 1.0);
    }
}
