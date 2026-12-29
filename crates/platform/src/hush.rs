//! Panics that say nothing. Rust writes the text of every panic to standard error before anything can catch it, and the
//! text can hold what the code was working on. A value that is only tried, such as a key or a password, must not get
//! there, so the work with it runs `hushed`. Whoever catches the panic says in words of its own what failed.

use std::cell::Cell;
use std::panic;
use std::sync::Once;

thread_local! {
    /// Whether this thread's panics are hushed now.
    static HUSHED: Cell<bool> = const { Cell::new(false) };
}

/// Puts the hook that knows `HUSHED` before the one that was there, once for the process.
static HOOK: Once = Once::new();

/// Runs `call`; a panic in it writes nothing to standard error. Every other thread's panics are written as before. A
/// thread that `call` starts is hushed only when it runs `hushed_alike`'s closure, as those of `within` and `Bounded`
/// do. One thread that holds a part of a tried value does not: `lazymkv-resolve` in `lazymkv-clients`, which does not
/// know this crate. It holds the host of an address, and as far as is known no panic there prints it. Def: the desktop
/// app's engine part, task 12. Use: the same.
pub fn hushed<T>(call: impl FnOnce() -> T) -> T {
    /// Sets the thread back as it was, also when `call` panics.
    struct Before(bool);
    impl Drop for Before {
        fn drop(&mut self) {
            HUSHED.set(self.0);
        }
    }
    HOOK.call_once(|| {
        let written = panic::take_hook();
        panic::set_hook(Box::new(move |info| {
            // A thread that is ending has no `HUSHED` any more, and it was not hushed for its end.
            if !HUSHED.try_with(Cell::get).unwrap_or(false) {
                written(info);
            }
        }));
    });
    let _before = Before(HUSHED.replace(true));
    call()
}

/// `call` for a thread that this one starts: hushed there when this thread is hushed now. Def: the desktop app's engine
/// part, task 12. Use: the same.
pub fn hushed_alike<T>(call: impl FnOnce() -> T) -> impl FnOnce() -> T {
    let hush = HUSHED.get();
    move || if hush { hushed(call) } else { call() }
}

/// Whether this thread's panics are hushed now.
#[cfg(test)]
pub(crate) fn is_hushed() -> bool {
    HUSHED.get()
}

#[cfg(test)]
mod tests {
    use std::process::Command;
    use std::thread;

    use super::*;

    /// What `a_hushed_panic_writes_nothing` runs as a program of its own, since the test harness holds back what a test
    /// writes.
    #[test]
    #[ignore = "a_hushed_panic_writes_nothing starts it"]
    fn panics_one_after_the_other() {
        let caught = |call: fn()| assert!(panic::catch_unwind(call).is_err());
        caught(|| panic!("said-first-1c7a"));
        hushed(|| caught(|| panic!("hidden-here-1c7a")));
        let elsewhere = hushed(|| thread::spawn(hushed_alike(|| panic!("hidden-elsewhere-1c7a"))));
        assert!(elsewhere.join().is_err());
        // The end of a hushed call by a panic also ends its hush.
        caught(|| hushed(|| panic!("hidden-inside-1c7a")));
        caught(|| panic!("said-last-1c7a"));
        assert!(thread::spawn(hushed_alike(|| panic!("said-elsewhere-1c7a"))).join().is_err());
    }

    #[test]
    fn a_hushed_panic_writes_nothing() {
        let run = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "hush::tests::panics_one_after_the_other", "--ignored", "--nocapture"])
            .output()
            .unwrap();
        let written = format!("{}{}", String::from_utf8_lossy(&run.stdout), String::from_utf8_lossy(&run.stderr));
        assert!(run.status.success(), "{written}");
        for said in ["said-first-1c7a", "said-last-1c7a", "said-elsewhere-1c7a"] {
            assert!(written.contains(said), "{said}: {written}");
        }
        assert!(!written.contains("hidden-"), "{written}");
    }
}
