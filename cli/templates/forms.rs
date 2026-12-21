include!(concat!(env!("OUT_DIR"), "/app.rs"));

#[derive(Default)]
struct Model {
    previews: usize,
    serial: usize,
}

impl App {
    fn setup(&mut self) {
        self.state.title = "Sprig Native".into();
        self.state.notes = "What changed?\nAdd a highlight here.".into();
        self.state.channel = "stable".into();
        self.state.audience = "team".into();
        for _ in 0..4 {
            self.add_line();
        }
        self.state.result = "Use Tab to move between fields.".into();
    }

    fn add_line(&mut self) {
        self.model.serial += 1;
        let id = self.model.serial;
        self.state
            .highlights
            .push((format!("line-{id}"), format!("Highlight {id}")));
        self.summary();
    }
    fn summary(&mut self) {
        self.state.status = format!("{} highlights", self.state.highlights.len());
    }
    fn on_add(&mut self, _: Click) {
        self.add_line();
    }
    fn on_remove(&mut self, event: Click) {
        if let Some(row) = event.row.filter(|&n| n < self.state.highlights.len()) {
            self.state.highlights.remove(row);
            self.summary();
        }
    }
    fn on_reverse(&mut self, _: Click) {
        self.state.highlights.reverse();
        self.summary();
    }

    fn on_review(&mut self, _: Click) {
        self.model.previews += 1;
        let s = &mut self.state;
        let notify = if s.notify { "notify" } else { "silent" };
        s.result = format!(
            "{} · {} · {} · {} · {} lines · {}",
            self.model.previews,
            s.title,
            s.channel,
            s.audience,
            s.notes.lines().count(),
            notify
        );
    }
}
