use std::{hint::black_box, path::Path, time::Instant};
fn main() {
    for file in [
        "pages/check.html",
        "pages/index.html",
        "../example/image-converter/ui/index.html",
        "target/compare/cards.html",
    ] {
        let image = sprig_compiler::compile_file(Path::new(file)).unwrap().0;
        let mut times = [0; 31];
        let bytes = image.rust().len();
        for ns in &mut times {
            let start = Instant::now();
            for _ in 0..64 {
                black_box(image.rust());
            }
            *ns = start.elapsed().as_nanos() / 64;
        }
        times.sort_unstable();
        println!("{file},{},{bytes},{}", image.variants.len(), times[15]);
    }
}
