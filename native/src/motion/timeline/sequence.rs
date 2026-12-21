use super::{Playback, Timeline};
type Callback = Box<dyn FnMut(bool)>;
pub(super) enum Step {
    Open(Option<f64>, bool),
    Close,
    Label(String, Option<f64>),
    Call(Option<f64>, Callback),
}
impl Timeline {
    fn cue(mut self, s: Step) -> Self {
        self.steps.push((self.entries.len(), s));
        self
    }
    /// Name the current end, including stagger resolved at bind time.
    pub fn label(self, name: impl Into<String>) -> Self {
        self.cue(Step::Label(name.into(), None))
    }
    pub fn label_at(self, name: impl Into<String>, seconds: f64) -> Self {
        self.cue(Step::Label(name.into(), Some(seconds)))
    }
    /// The callback receives true on forward crossings and false on reverse.
    pub fn call(self, f: impl FnMut(bool) + 'static) -> Self {
        self.cue(Step::Call(None, Box::new(f)))
    }
    pub fn call_at(self, seconds: f64, f: impl FnMut(bool) + 'static) -> Self {
        self.cue(Step::Call(Some(seconds), Box::new(f)))
    }
    /// Append a single-pass child with local timing.
    pub fn nest(self, child: Timeline) -> Self {
        self.insert_child(None, child)
    }
    pub fn nest_at(self, seconds: f64, child: Timeline) -> Self {
        self.insert_child(Some(seconds), child)
    }
    fn insert_child(self, at: Option<f64>, child: Timeline) -> Self {
        let mut parent = self.cue(Step::Open(at, child.forever || child.repeat != 0));
        let offset = parent.entries.len();
        parent
            .steps
            .extend(child.steps.into_iter().map(|(n, s)| (n + offset, s)));
        parent.entries.extend(child.entries);
        parent.cue(Step::Close)
    }
}
#[derive(Default)]
pub(super) struct Cues {
    labels: Vec<(String, f64)>,
    pub(super) calls: Vec<(f64, Callback)>,
}
pub(super) struct Plan {
    steps: std::iter::Peekable<std::vec::IntoIter<(usize, Step)>>,
    parents: Vec<(f64, f64)>,
    origin: f64,
    cues: Cues,
}
impl Plan {
    pub(super) fn new(steps: Vec<(usize, Step)>) -> Self {
        Self {
            steps: steps.into_iter().peekable(),
            parents: vec![],
            origin: 0.,
            cues: Cues::default(),
        }
    }
    pub(super) fn time(&self, end: f64, at: Option<f64>) -> Result<f64, String> {
        let t = at.map_or(end, |v| self.origin + v);
        if !t.is_finite() || t < self.origin {
            return Err("invalid offset".into());
        }
        Ok(t)
    }
    pub(super) fn process(&mut self, index: usize, end: &mut f64) -> Result<(), String> {
        while let Some((_, step)) = self.steps.next_if(|(n, _)| *n == index) {
            match step {
                Step::Open(at, repeating) => {
                    if repeating {
                        return Err("repeat the outer timeline only".into());
                    }
                    self.parents.push((self.origin, *end));
                    self.origin = self.time(*end, at)?;
                    *end = self.origin;
                }
                Step::Close => {
                    let (base, prior) = self.parents.pop().unwrap();
                    self.origin = base;
                    *end = prior.max(*end);
                }
                Step::Label(name, at) => {
                    if name.trim().is_empty() || self.cues.labels.iter().any(|(n, _)| n == &name) {
                        return Err("empty or duplicate label".into());
                    }
                    self.cues.labels.push((name, self.time(*end, at)?));
                }
                Step::Call(at, f) => {
                    let when = self.time(*end, at)?;
                    *end = end.max(when);
                    // Most cues arrive in author order. Keep equal-time callbacks stable
                    // without linking a second general-purpose sort.
                    let calls = &mut self.cues.calls;
                    let i = calls.partition_point(|(t, _)| *t <= when);
                    calls.insert(i, (when, f));
                }
            }
        }
        Ok(())
    }
    pub(super) fn finish(self, span: f64) -> Result<Cues, String> {
        if self.cues.labels.iter().any(|(_, t)| *t > span) {
            return Err("label past end".into());
        }
        Ok(self.cues)
    }
}
impl Playback {
    pub fn label_time(&self, name: &str) -> Option<f64> {
        self.cues
            .labels
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, t)| *t)
    }
    pub fn seek_label(&mut self, name: &str) -> bool {
        let Some(t) = self.label_time(name) else {
            return false;
        };
        self.seek(t);
        true
    }
    /// Traverse crossed passes in playback order. Include arrivals only at yoyo turns.
    pub(super) fn dispatch(&mut self, to: f64) {
        let from = self.position;
        if from == to {
            return;
        }
        let forward = to > from;
        let mut pass = if forward {
            (from / self.span).floor()
        } else {
            (from / self.span).ceil() - 1.
        };
        // Bound catch-up after suspension or an extremely short repeating tween.
        // Keep the most recent passes, including the one containing the new pose.
        let last = if forward {
            (to / self.span).ceil() - 1.
        } else {
            (to / self.span).floor()
        };
        pass = if forward {
            pass.max(last - 1023.)
        } else {
            pass.min(last + 1023.)
        };
        for _ in 0..1024 {
            let lo = pass * self.span;
            let hi = (pass + 1.) * self.span;
            let flipped = self.yoyo && pass.rem_euclid(2.) == 1.;
            let direction = forward != flipped;
            let start = if forward { from.max(lo) } else { from.min(hi) };
            let boundary = if forward { lo } else { hi };
            let include = start == boundary
                && (!self.yoyo || (forward && lo == 0.) || (!forward && hi == self.total));
            let crossed = |t: f64| {
                let at = if t == 0. {
                    if flipped { hi } else { lo }
                } else if t == self.span {
                    if flipped { lo } else { hi }
                } else if flipped {
                    hi - t
                } else {
                    lo + t
                };
                if forward {
                    at <= to && (at > start || (include && at == start))
                } else {
                    at >= to && (at < start || (include && at == start))
                }
            };
            if direction {
                for (t, f) in &mut self.cues.calls {
                    if crossed(*t) {
                        f(true)
                    }
                }
            } else {
                for (t, f) in self.cues.calls.iter_mut().rev() {
                    if crossed(*t) {
                        f(false)
                    }
                }
            }
            if pass == last {
                break;
            }
            pass += if forward { 1. } else { -1. };
        }
    }
}
