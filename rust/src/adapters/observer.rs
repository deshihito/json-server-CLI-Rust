/// Small Rust analogue of the lowdb Observer adapter. The server uses direct
/// store locking rather than lowdb, but this type is kept so the converted
/// module structure remains meaningful and testable.
pub struct Observer<T> {
    pub on_read_start: Box<dyn FnMut() + Send>,
    pub on_read_end: Box<dyn FnMut(&T) + Send>,
    pub on_write_start: Box<dyn FnMut() + Send>,
    pub on_write_end: Box<dyn FnMut() + Send>,
    inner: T,
}

impl<T> Observer<T> {
    pub fn new(inner: T) -> Self {
        Self {
            on_read_start: Box::new(|| {}),
            on_read_end: Box::new(|_| {}),
            on_write_start: Box::new(|| {}),
            on_write_end: Box::new(|| {}),
            inner,
        }
    }

    pub fn read<R>(&mut self, mut read: impl FnMut(&T) -> R) -> R {
        (self.on_read_start)();
        let data = read(&self.inner);
        (self.on_read_end)(&self.inner);
        data
    }

    pub fn write<R>(&mut self, mut write: impl FnMut(&mut T) -> R) -> R {
        (self.on_write_start)();
        let result = write(&mut self.inner);
        (self.on_write_end)();
        result
    }

    pub fn inner(&self) -> &T {
        &self.inner
    }

    pub fn inner_mut(&mut self) -> &mut T {
        &mut self.inner
    }
}
