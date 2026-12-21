use sprig_native::component::Component;

pub struct Counter {
    pub count: i32,
    start: i32,
}

pub enum Action {
    Add,
    Reset,
}

impl Component for Counter {
    type Props = i32;
    type Message = Action;

    fn mount(start: i32) -> Self {
        Self { start, count: start }
    }

    fn update(&mut self, action: Action) {
        self.count = match action {
            Action::Add => self.count.saturating_add(1),
            Action::Reset => self.start,
        };
    }
}
