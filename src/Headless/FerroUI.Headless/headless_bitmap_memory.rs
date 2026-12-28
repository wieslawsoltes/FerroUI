//! The memory a headless bitmap hands out when it is locked.

pub(crate) use kept::{KeptMemory, LentMemory};

/// Each lock has memory of its own, as in the original.
#[cfg(not(feature = "language-binding"))]
mod kept {
    use std::cell::RefCell;

    #[derive(Default)]
    pub(crate) struct KeptMemory(());

    pub(crate) struct LentMemory(RefCell<Vec<u8>>);

    impl KeptMemory {
        pub(crate) fn lend(&self, length: usize) -> LentMemory {
            LentMemory(RefCell::new(vec![0u8; length]))
        }

        pub(crate) fn version(&self) -> i32 {
            0
        }
    }

    impl LentMemory {
        pub(crate) fn address(&self) -> *mut u8 {
            self.0.borrow_mut().as_mut_ptr()
        }

        pub(crate) fn with_data(&self, access: &mut dyn FnMut(&mut [u8])) {
            access(&mut self.0.borrow_mut());
        }

        pub(crate) fn give_back(&self) {}
    }
}

/// A language binding locks the pixels itself: they stay at one place from the first lock on, for one thread at a time.
#[cfg(feature = "language-binding")]
mod kept {
    use ferroui_graphics_contracts::platform::{Held, HeldPixels};
    use std::cell::RefCell;
    use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

    #[derive(Default)]
    pub(crate) struct KeptMemory {
        memory: OnceLock<Arc<Mutex<Vec<u8>>>>,
        pub(crate) held: HeldPixels,
    }

    pub(crate) struct LentMemory {
        memory: Arc<Mutex<Vec<u8>>>,
        held: RefCell<Option<Held>>,
    }

    impl KeptMemory {
        pub(crate) fn lend(&self, length: usize) -> LentMemory {
            let held = self.held.enter();
            let memory = self.memory.get_or_init(|| Arc::new(Mutex::new(vec![0; length]))).clone();
            LentMemory { memory, held: RefCell::new(Some(held)) }
        }

        pub(crate) fn version(&self) -> i32 {
            self.held.version()
        }
    }

    impl LentMemory {
        fn bytes(&self) -> MutexGuard<'_, Vec<u8>> {
            self.memory.lock().unwrap_or_else(PoisonError::into_inner)
        }

        pub(crate) fn address(&self) -> *mut u8 {
            self.bytes().as_mut_ptr()
        }

        pub(crate) fn with_data(&self, access: &mut dyn FnMut(&mut [u8])) {
            access(&mut self.bytes());
        }

        pub(crate) fn give_back(&self) {
            self.held.take();
        }
    }
}
