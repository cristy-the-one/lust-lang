// expect: L0110
// rustc E0308: the arms join before the borrow coerces: `&str` and `String` have no common type.
fn len(s: &str) -> usize { s.len() }
fn main() { let c = std::env::args().count() > 3; println!("{}", len(&if c { "a" } else { String::new() })); }
