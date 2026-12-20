#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod demo;
mod layout;
use graphics::Graphics;
use sprig_native::{graphics, host};
impl host::Application for demo::Demo {
    type Page = layout::Page;
    fn layout(&self, g: &Graphics, w: u32, h: f32) -> windows::core::Result<Self::Page> {
        Ok(layout::layout(w, h, |s, z, b| g.measure(s, z, b)))
    }
    fn paint(&self, g: &Graphics, p: &Self::Page, h: f32) -> windows::core::Result<()> {
        self.paint(g, p, h)
    }
    fn scroll_by(&mut self, p: &Self::Page, h: f32, dy: f32) {
        self.scroll = (self.scroll - dy).clamp(0., (p.height - h).max(0.));
    }
    fn click(&mut self, p: &Self::Page, x: f32, y: f32) {
        self.click(p, x, y)
    }
    fn slide(&mut self, x: f32) -> bool {
        self.slide(x)
    }
    fn release(&mut self) {
        self.release()
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    host::run(
        demo::Demo::default(),
        "Sprig Native  •  Form Studio",
        std::time::Instant::now(),
    )
}
