use sprig_native::{by_id, nodes, table_bytes};
fn main() {
    let start = std::time::Instant::now();
    let width = std::env::args()
        .nth(1)
        .map(|v| v.parse::<u32>().expect("expected width in pixels"))
        .unwrap_or(1040);
    let main = nodes().find(|n| n.tag() == Some("main")).unwrap();
    let columns = main.style(width, "grid-template-columns").unwrap();
    let color = by_id("shuffle")
        .unwrap()
        .style(width, "background")
        .unwrap();
    let elapsed = start.elapsed();
    println!(
        "Sprig Native | {} nodes | {} bytes of tables | {width}px | main columns {columns} | shuffle background {color} | initial queries {elapsed:?}",
        nodes().len(),
        table_bytes()
    );
}
