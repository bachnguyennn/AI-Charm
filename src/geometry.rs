pub fn is_inside_display(x: i32, y: i32) -> bool {
    if !(0..360).contains(&x) || !(0..360).contains(&y) {
        return false;
    }

    let dx = x - 180;
    let dy = y - 180;

    dx * dx + dy * dy <= 180 * 180
}

#[cfg(test)]
mod tests {
    use super::is_inside_display;

    #[test]
    fn center_is_inside_display() {
        assert!(is_inside_display(180, 180));
    }

    #[test]
    fn top_edge_is_inside_display() {
        assert!(is_inside_display(180, 0));
    }

    #[test]
    fn point_inside_display_is_inside() {
        assert!(is_inside_display(100, 100));
    }

    #[test]
    fn corner_is_outside_display() {
        assert!(!is_inside_display(0, 0));
    }

    #[test]
    fn bottom_right_corner_is_outside_display() {
        assert!(!is_inside_display(359, 359));
    }

    #[test]
    fn near_corner_is_outside_display() {
        assert!(!is_inside_display(10, 10));
    }

    #[test]
    fn negative_x_is_outside_display() {
        assert!(!is_inside_display(-1, 180));
    }

    #[test]
    fn x_at_width_is_outside_display() {
        assert!(!is_inside_display(360, 180));
    }

    #[test]
    fn y_at_height_is_outside_display() {
        assert!(!is_inside_display(180, 360));
    }

    #[test]
    fn last_valid_x_is_inside_display() {
        assert!(is_inside_display(359, 180));
    }
}
