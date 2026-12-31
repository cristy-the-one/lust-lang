// expect: L0110
// rustc E0308: the arms join before the borrow unsizes: two array lengths have no common type.
fn sum(v: &[i32]) -> i32 { v.iter().sum() }
fn main() { let c = std::env::args().count() > 3; println!("{}", sum(&if c { [1, 2] } else { [3, 4, 5] })); }
