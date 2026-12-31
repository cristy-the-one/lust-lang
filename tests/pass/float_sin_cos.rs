// `sin_cos` on f64 and f32: std defines it as `(self.sin(), self.cos())`,
// so both halves are the platform library's bits.
fn on_circle(r: f64, deg: f64) -> [f64; 2] {
    let (s, c) = deg.to_radians().sin_cos();
    [r * c, r * s]
}

fn main() {
    for x in [0.0f64, -0.0, 0.5, -1.25, 1.0, 3.0, 1e-8, 100.0, 1e22, f64::NAN, f64::INFINITY] {
        let (s, c) = x.sin_cos();
        println!("{:?} {:?} {:?}", x, s, c);
        assert!(s.to_bits() == x.sin().to_bits() || s.is_nan());
        assert!(c.to_bits() == x.cos().to_bits() || c.is_nan());
    }
    for x in [0.0f32, 0.5, -1.25, 3.0, 100.0] {
        println!("f32 {:?} {:?}", x, x.sin_cos());
    }
    println!("{:?} {:?}", on_circle(10.0, 30.0), 1.0f64.sin_cos().1);
    let mut calls = 0;
    let mut next = || {
        calls += 1;
        0.25f64 * calls as f64
    };
    let pair = next().sin_cos();
    println!("{:?} {}", pair, calls);
    let v: Vec<(f64, f64)> = (0..3).map(|k| (k as f64).sin_cos()).collect();
    println!("{:?} {:?}", v, f64::sin_cos(2.0));
}
