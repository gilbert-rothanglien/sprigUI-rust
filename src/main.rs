#![cfg_attr(
    not(any(debug_assertions, feature = "benchmark")),
    windows_subsystem = "windows"
)]
use sprig_ui::{App, json};

fn main() -> sprig_ui::Result {
    #[cfg(feature = "benchmark")]
    let start = std::time::Instant::now();
    let mut seed = 0x12345678_u32;
    App::new(
        "Sprig  •  Form Studio",
        include_str!(concat!(env!("OUT_DIR"), "/page.html")),
    )
    .size(1040, 700)
    .run(move |name| match name {
        "ready" => {
            #[cfg(feature = "benchmark")]
            println!("{}", start.elapsed().as_micros());
            Some(json!({"version": env!("CARGO_PKG_VERSION")}))
        }
        "shuffle" => {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            Some(json!(seed))
        }
        _ => None,
    })
}
