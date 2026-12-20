# Sprig Convert

Run `cargo run --release --locked` here on Windows. Open or drop an image, choose an output format, then convert to a new filename. The included illustration works as a sample. WebP export uses the quality setting. Output options are defined in src/codec.rs.

This app converts one still frame. It does not preserve animation or guarantee metadata retention. Image size and memory limits apply. Supported codecs vary by format and profile.

The window uses Sprig Native with precompiled HTML and CSS in ui/. Rust supplies file dialogs, image processing, preview pixels and data bindings. Run `cargo test --release --locked` to check the codecs.

