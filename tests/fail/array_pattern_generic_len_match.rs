// expect: L0115
// rustc E0004: the generic call's array is `[i32; 2]`, and `[2, _]` is not covered.
fn same<T, const N: usize>(a: [T; N]) -> [T; N] {
    a
}
fn main() {
    match same([1, 2]) {
        [1, b] => println!("{b}"),
    }
}
