// expect: L0110
// rustc E0527: the generic call's array has two elements, as its argument does, and the pattern one.
fn same<T, const N: usize>(a: [T; N]) -> [T; N] {
    a
}
fn main() {
    let [a] = same([1, 2]);
    println!("{a}");
}
