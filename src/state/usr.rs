use crate::MainThread;
use meowtonin::{byond_fn, ByondValue};
use std::cell::RefCell;

static USR: MainThread<RefCell<Option<ByondValue>>> = MainThread::new(RefCell::new(None));
static USR_STACK: MainThread<RefCell<Vec<Option<ByondValue>>>> =
    MainThread::new(RefCell::new(Vec::new()));

/// Pass a mob/value to be exposed as `dm.usr` on the next Luau invocation.
///
/// Prefer the `DREAMLUAU_SET_USR` convenience macro when passing the current `usr`.
#[byond_fn(name = "DREAMLUAU_SET_USR_TO")]
pub fn set_usr(
    /// value to expose as `dm.usr`
    new_usr: &ByondValue,
) {
    USR.with_borrow_mut(|usr| {
        usr.replace(new_usr.clone());
    });
}

pub fn push_usr() {
    let next = USR.with_borrow_mut(Option::take);
    USR_STACK.with_borrow_mut(|stack| stack.push(next));
}

pub fn pop_usr() {
    USR_STACK.with_borrow_mut(|stack| {
        stack.pop();
    });
}

pub fn peek_usr() -> Option<ByondValue> {
    USR_STACK.with_borrow(|stack| stack.iter().rev().find_map(|opt| opt.as_ref()).cloned())
}
