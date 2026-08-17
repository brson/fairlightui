fn main() {
    let s = fairlightui_io::read(std::env::args().nth(1).unwrap()).expect("read");
    println!("{}", s.display.snapshot());
}
