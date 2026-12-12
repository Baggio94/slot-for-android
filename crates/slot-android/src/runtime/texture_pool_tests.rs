use super::cyclic_distance;

#[test]
fn the_first_carts_left_neighbour_is_the_last_cart() {
    assert_eq!(cyclic_distance(0, 9, 10), 1);
    assert_eq!(cyclic_distance(9, 0, 10), 1);
    assert_eq!(cyclic_distance(0, 5, 10), 5);
    assert_eq!(cyclic_distance(3, 4, 10), 1);
    assert_eq!(cyclic_distance(0, 0, 1), 0);
    assert_eq!(cyclic_distance(0, 0, 0), 0);
}
