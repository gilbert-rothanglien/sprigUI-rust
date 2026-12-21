include!(concat!(env!("OUT_DIR"), "/app.rs"));
mod counter;
use counter::{Action, Counter};
use sprig_native::component::Instance;

#[derive(Default)]
struct Model {
    daily: Instance<Counter>,
}

impl App {
    fn setup(&mut self) {
        self.state.daily_total = self.model.daily.get().count.to_string();
    }

    fn on_add(&mut self, _: Click) {
        self.model.daily.dispatch(Action::Add);
        self.setup();
    }

    fn on_reset(&mut self, _: Click) {
        self.model.daily.dispatch(Action::Reset);
        self.setup();
    }
}
