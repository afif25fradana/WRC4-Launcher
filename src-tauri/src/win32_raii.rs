use windows::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};

#[derive(Debug)]
pub struct OwnedHandle(HANDLE);

impl OwnedHandle {
    pub fn new(handle: HANDLE) -> Option<Self> {
        if handle.0.is_null() || handle == INVALID_HANDLE_VALUE {
            None
        } else {
            Some(Self(handle))
        }
    }

    pub fn as_raw(&self) -> HANDLE {
        self.0
    }

    pub fn into_raw(self) -> HANDLE {
        let raw = self.0;
        std::mem::forget(self);
        raw
    }
}

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if !self.0.0.is_null() && self.0 != INVALID_HANDLE_VALUE {
            // SAFETY: `OwnedHandle::new` guarantees a non-null, non-invalid handle owned solely by `self`.
            let _ = unsafe { CloseHandle(self.0) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::OwnedHandle;
    use windows::Win32::Foundation::{HANDLE, INVALID_HANDLE_VALUE};
    use windows::Win32::System::Threading::{CreateEventW, SetEvent};

    #[test]
    fn rejects_null_handle() {
        assert!(OwnedHandle::new(HANDLE::default()).is_none());
    }

    #[test]
    fn rejects_invalid_handle_value() {
        assert!(OwnedHandle::new(INVALID_HANDLE_VALUE).is_none());
    }

    #[test]
    fn wraps_valid_event_handle_and_closes_on_drop() {
        // SAFETY: Passing null security attributes and unnamed manual-reset event.
        let raw = unsafe { CreateEventW(None, true, false, None) }.expect("CreateEventW");
        let owned = OwnedHandle::new(raw).expect("valid event handle");
        assert_eq!(owned.as_raw(), raw);

        // SAFETY: `raw` is a live event handle owned by `owned`.
        assert!(unsafe { SetEvent(raw) }.is_ok());

        drop(owned);

        // SAFETY: Checking that `Drop` closed `raw` via `CloseHandle`.
        assert!(unsafe { SetEvent(raw) }.is_err());
    }

    #[test]
    fn into_raw_transfers_ownership_without_closing() {
        // SAFETY: Passing null security attributes and unnamed manual-reset event.
        let raw = unsafe { CreateEventW(None, true, false, None) }.expect("CreateEventW");
        let owned = OwnedHandle::new(raw).expect("valid event handle");
        let transferred = owned.into_raw();
        assert_eq!(transferred, raw);

        // SAFETY: `transferred` must still be open because ownership was transferred.
        assert!(unsafe { SetEvent(transferred) }.is_ok());

        let cleanup = OwnedHandle::new(transferred).expect("re-wrap transferred handle");
        drop(cleanup);
    }
}
