// `&if c { a } else { b }` where `&str`, `&[T]` or `&dyn Tr` is expected: the
// unsized type is only a hint to the operand (rustc's `ExpectRvalueLikeUnsized`).
// The branches join on their own type, and the borrow coerces.
use std::fmt::Display;

struct Loud(&'static str);
impl Drop for Loud {
    fn drop(&mut self) {
        println!("drop {}", self.0);
    }
}
trait Say {
    fn say(&self) -> String;
}
impl Say for Loud {
    fn say(&self) -> String {
        format!("I am {}", self.0)
    }
}

fn len(s: &str) -> usize {
    s.len()
}
fn sum(v: &[i32]) -> i32 {
    v.iter().sum()
}
fn hear(d: &dyn Say) -> String {
    d.say()
}
fn show(d: &dyn Display) -> String {
    format!("<{d}>")
}
fn word(n: usize) -> String {
    "ab".repeat(n)
}

fn main() {
    for n in 0..4usize {
        let a = len(&if n > 1 { word(n) } else { word(9) });
        let b = len(&match n {
            0 => word(1),
            1 => format!("{n}{n}{n}"),
            _ => String::new(),
        });
        let c = len(&{
            let w = word(n);
            if n == 2 { w } else { w + "!" }
        });
        let some = if n % 2 == 0 { Some(n) } else { None };
        let d = len(&if let Some(k) = some && k > 0 { word(k) } else { "none".to_string() });
        let e = len(&if n == 0 { word(1) } else if n == 1 { word(2) } else { word(3) });
        println!("{n}: {a} {b} {c} {d} {e}");
        println!("{n}: {} {}", sum(&if n > 1 { vec![1, 2, n as i32] } else { Vec::new() }), sum(&if n > 1 { [1, 2] } else { [3, 4] }));
        println!("{n}: {}", hear(&if n > 1 { Loud("big") } else { Loud("small") }));
        println!("{n}: {}", show(&if n > 1 { 1.5 } else { 2.5 }));
        let kept: &str = &if n > 1 { word(1) } else { word(2) };
        println!("{n}: {kept}");
    }
    let s = String::from("a place still derefs");
    println!("{} {}", len(&s), len(&{ &s }));
}
