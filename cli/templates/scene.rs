include!(concat!(env!("OUT_DIR"), "/app.rs"));
use sprig_scene::{Cube, Scene};

#[derive(Default)]
struct Model {
    scene: Scene,
    angle: f32,
}

impl App {
    fn setup(&mut self) {
        self.model.scene.clear(0x203044);
        self.model.scene.add(Cube::new().color(0x87ebc2).rotate(22., self.model.angle + 30.));
        self.model.scene.render(256, 256).unwrap();
    }

    fn on_rotate(&mut self, _: Click) {
        self.model.angle = (self.model.angle + 15.) % 360.;
        self.setup();
    }
}
