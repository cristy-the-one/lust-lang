// expect: L0541
// rustc `unconditional_panic`: the generic call's array is `[i32; 2]`.
fn same<T, const N: usize>(a: [T; N]) -> [T; N] {
    a
}
fn main() {
    let a = same([1, 2]);
    println!("{}", a[5]);
}
