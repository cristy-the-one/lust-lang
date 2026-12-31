// expect: L0110
// rustc E0308: the arms join before the borrow unsizes: two types behind one `&dyn Say`.
trait Say { fn say(&self) -> i32; }
struct A; struct B;
impl Say for A { fn say(&self) -> i32 { 1 } }
impl Say for B { fn say(&self) -> i32 { 2 } }
fn hear(d: &dyn Say) -> i32 { d.say() }
fn main() { let c = std::env::args().count() > 3; println!("{}", hear(&if c { A } else { B })); }
