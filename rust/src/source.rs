//! Where a document's bytes are: in memory, or in a file that is read as it is needed.

use std::{fs::File, io, ops::Deref, path::Path, sync::Arc};

/// The bytes of a PDF. Cheap to clone.
#[derive(Clone)]
pub struct Source(Arc<Held>);

enum Held {
    Vec(Vec<u8>),
    Shared(Arc<[u8]>),
    Static(&'static [u8]),
    #[cfg(unix)]
    Mapped(map::Map),
}

impl Source {
    /// Bytes that are there as long as the program runs, such as a file built into it. Other slices are copied.
    pub fn from_static(bytes: &'static [u8]) -> Self { Self(Arc::new(Held::Static(bytes))) }

    /// A file, which is mapped into memory where the system can, so that only the parts that pages need are read, however large it is.
    /// Replace the file with a new one to change it, as most programs do when they save. Writing into it or cutting it short while a
    /// document is open changes what is drawn, and may end the program.
    pub fn file(path: impl AsRef<Path>) -> io::Result<Self> {
        let mut file = File::open(path)?;
        #[cfg(unix)]
        if let Some(map) = map::Map::new(&file)? { return Ok(Self(Arc::new(Held::Mapped(map)))); }
        let mut bytes = Vec::new();
        io::Read::read_to_end(&mut file, &mut bytes)?;
        Ok(bytes.into())
    }
}

impl Deref for Source {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        match &*self.0 {
            Held::Vec(v) => v,
            Held::Shared(s) => s,
            Held::Static(s) => s,
            #[cfg(unix)]
            Held::Mapped(m) => m.bytes(),
        }
    }
}

impl Default for Source {
    fn default() -> Self { Vec::new().into() }
}

impl From<Vec<u8>> for Source {
    fn from(v: Vec<u8>) -> Self { Self(Arc::new(Held::Vec(v))) }
}

impl From<Arc<[u8]>> for Source {
    fn from(s: Arc<[u8]>) -> Self { Self(Arc::new(Held::Shared(s))) }
}

impl From<&[u8]> for Source {
    fn from(s: &[u8]) -> Self { s.to_vec().into() }
}

impl<const N: usize> From<&[u8; N]> for Source {
    fn from(s: &[u8; N]) -> Self { s.to_vec().into() }
}

#[cfg(unix)]
mod map {
    use std::{ffi::c_void, fs::File, io, os::fd::AsRawFd, ptr};

    extern "C" {
        fn mmap(at: *mut c_void, len: usize, protection: i32, flags: i32, fd: i32, offset: i64) -> *mut c_void;
        fn munmap(at: *mut c_void, len: usize) -> i32;
    }
    const PROT_READ: i32 = 1;
    const MAP_PRIVATE: i32 = 2;

    pub struct Map {
        at: *const u8,
        len: usize,
    }

    // SAFETY: the pages are read-only and stay until the last owner drops the map.
    unsafe impl Send for Map {}
    unsafe impl Sync for Map {}

    impl Map {
        /// `None` when the file cannot be mapped, as an empty one or a pipe.
        pub fn new(file: &File) -> io::Result<Option<Self>> {
            let about = file.metadata()?;
            // The last argument of `mmap` is 64 bits wide on 64-bit systems only.
            if !about.is_file() || about.len() == 0 || cfg!(not(target_pointer_width = "64")) { return Ok(None); }
            let len = about.len() as usize;
            // SAFETY: a new private mapping of an open file, placed by the system.
            let at = unsafe { mmap(ptr::null_mut(), len, PROT_READ, MAP_PRIVATE, file.as_raw_fd(), 0) };
            if at as isize == -1 { return Ok(None); }
            Ok(Some(Self { at: at as *const u8, len }))
        }

        // SAFETY of the slice: `at` is the start of `len` mapped bytes, and `file` tells callers to leave the file alone.
        pub fn bytes(&self) -> &[u8] { unsafe { std::slice::from_raw_parts(self.at, self.len) } }
    }

    impl Drop for Map {
        // SAFETY: unmaps what `new` mapped, once.
        fn drop(&mut self) { unsafe { munmap(self.at as *mut c_void, self.len) }; }
    }
}
