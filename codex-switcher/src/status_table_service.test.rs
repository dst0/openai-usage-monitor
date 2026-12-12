use super::plan_label;

#[test]
fn plan_label_keeps_fractional_multipliers() {
    assert_eq!(plan_label("plus", 20.0), "plus   20x");
    assert_eq!(plan_label("team", 1.0), "team    1x");
    assert_eq!(plan_label("free", 0.2), "free  0.2x");
    assert_eq!(plan_label("pro", 2.5), "pro   2.5x");
    // Every label still fits the 11-character PLAN (MULT) column.
    for multiplier in [0.2, 1.0, 2.5, 20.0] {
        assert!(plan_label("plus", multiplier).chars().count() <= 11);
    }
}
