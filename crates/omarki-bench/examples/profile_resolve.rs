fn main() {
    let (doc, page) = omarki_bench::landing(10);
    let mut n = 0;
    for _ in 0..200 {
        n += omarki_core::Resolver::new(&doc)
            .resolve(page)
            .unwrap()
            .count();
    }
    println!("{n}");
}
