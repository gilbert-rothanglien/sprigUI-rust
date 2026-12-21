//! Rust-owned component instances. One value per mounted instance, no registry.
pub trait Component: Sized {
    type Props;
    type Message;

    fn mount(props: Self::Props) -> Self;
    fn update(&mut self, message: Self::Message);
    fn unmount(&mut self) {}
}

/// Mount on construction and unmount on drop. Hiding a DOM node does not drop its owner.
#[repr(transparent)]
pub struct Instance<C: Component>(C);

impl<C: Component> Instance<C> {
    pub fn new(props: C::Props) -> Self {
        Self(C::mount(props))
    }

    pub fn dispatch(&mut self, message: C::Message) -> &C {
        self.0.update(message);
        self.get()
    }

    pub fn get(&self) -> &C {
        &self.0
    }
}

impl<C: Component> Default for Instance<C>
where
    C::Props: Default,
{
    fn default() -> Self {
        Self::new(Default::default())
    }
}

impl<C: Component> Drop for Instance<C> {
    fn drop(&mut self) {
        self.0.unmount();
    }
}

#[test]
fn isolated_state_and_lifetime() {
    use std::{cell::Cell, rc::Rc};
    struct Count(i32, Rc<Cell<i32>>);
    impl Component for Count {
        type Props = (i32, Rc<Cell<i32>>);
        type Message = i32;
        fn mount((start, live): Self::Props) -> Self {
            live.set(live.get() + 1);
            Self(start, live)
        }
        fn update(&mut self, delta: i32) {
            self.0 += delta;
        }
        fn unmount(&mut self) {
            self.1.set(self.1.get() - 1);
        }
    }
    let live = Rc::new(Cell::new(0));
    let mut a = Instance::<Count>::new((1, live.clone()));
    let b = Instance::<Count>::new((5, live.clone()));
    assert_eq!(live.get(), 2);
    assert_eq!(a.dispatch(2).0, 3);
    assert_eq!(b.get().0, 5);
    assert_eq!(size_of::<Instance<Count>>(), size_of::<Count>());
    drop(a);
    assert_eq!(live.get(), 1);
    drop(b);
    assert_eq!(live.get(), 0);
}
