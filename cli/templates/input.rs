include!(concat!(env!("OUT_DIR"), "/app.rs"));

#[derive(Default)]
struct Model {
    initial: String,
}

impl App {
    fn setup(&mut self) {
        self.model.initial = "Sprig Native".into();
        self.state.title.clone_from(&self.model.initial);
    }

    fn on_clear(&mut self, _: Click) {
        self.state.title.clear();
    }
}
