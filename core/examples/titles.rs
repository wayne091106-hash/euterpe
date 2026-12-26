//! Prints how each "title<TAB>channel" line of a file is read. Use it to check changes to the title rules.
fn main() {
    let f = std::env::args().nth(1).expect("a file with one title<TAB>channel per line");
    for l in std::fs::read_to_string(f).expect("readable").lines() { let (t, c) = l.split_once('\t').unwrap_or((l, "")); let x = euterpe_core::titles::clean(t, c, true); println!("{} / {} [{}]\t\t{}", x.name, x.by, x.note, t); }
}
