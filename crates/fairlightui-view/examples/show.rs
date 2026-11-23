//! Print a `.flui` file's display list.

fn main() {
    let s = fairlightui_view::scenefile::read(std::env::args().nth(1).unwrap()).expect("read");
    println!("{}", s.display.snapshot());
}
