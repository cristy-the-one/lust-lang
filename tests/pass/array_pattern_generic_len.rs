// A generic call returns an array whose length is a const parameter: a pattern on it knows the
// length the arguments gave, and gives one where nothing else does.
const T: [[f64; 3]; 3] = [[0.0, 1.0, 2.0], [1.0, 3.0, 4.0], [2.0, 5.0, 9.0]];

fn table<const N: usize>(t: &[[f64; N]], x: f64) -> [f64; N] {
    let mut i = 0;
    while i + 2 < t.len() && t[i + 1][0] < x {
        i += 1;
    }
    let (a, b) = (&t[i], &t[i + 1]);
    let k = (x - a[0]) / (b[0] - a[0]);
    let mut out = [0.0; N];
    for j in 0..N {
        out[j] = a[j] + (b[j] - a[j]) * k;
    }
    out
}

fn same<T, const N: usize>(a: [T; N]) -> [T; N] {
    a
}

fn counted<const N: usize>() -> [usize; N] {
    let mut out = [0; N];
    for (i, o) in out.iter_mut().enumerate() {
        *o = i * 10 + N;
    }
    out
}

struct Row<const N: usize> {
    cells: [i32; N],
}

fn row<const N: usize>(cells: [i32; N]) -> Row<N> {
    Row { cells }
}

fn main() {
    let [_, a, b] = table(&T, 1.5);
    println!("{a} {b}");
    let [x, y] = same([7, 8]);
    println!("{x} {y}");
    let [p, .., q] = same([1, 2, 3, 4]);
    println!("{p} {q}");
    let [head, rest @ ..] = same([1u8, 2, 3]);
    println!("{head} {rest:?} {}", rest.len());
    let (n, [r, s]) = (1, same([5, 6]));
    println!("{n} {r} {s}");
    let Row { cells: [c, d, e] } = row([1, 2, 3]);
    println!("{}", c + d * e);
    let [s1, s2] = same([String::from("one"), String::from("two")]);
    println!("{s2}{s1}");
    let [f, g, h] = counted();
    println!("{f} {g} {h}");
    let [[i, j], [k, l]] = same([counted(), counted()]);
    println!("{}", i + j + k + l);
    let &[u, v] = &same([3, 4]);
    println!("{}", u * v);
    match same([1, 2]) {
        [1, z] => println!("one, {z}"),
        [w, z] => println!("{w} {z}"),
    }
    match same([true, false]) {
        [true, _] => println!("starts true"),
        [false, _] => println!("starts false"),
    }
    let sum = |[a, b]: [i32; 2]| a + b;
    println!("{}", sum(same([20, 22])));
    for [a, b] in [same([1, 2]), same([3, 4])] {
        println!("{}", a * b);
    }
    if let [a, 9] = same([8, 9]) {
        println!("{a}");
    }
}
