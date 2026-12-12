use super::{clear_errno, MonitorLogDirectoryReader, MAX_DIRECTORY_ENTRIES};
use std::cell::{Cell, UnsafeCell};
use std::fs::{self, File};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static READDIR_CALLS: AtomicUsize = AtomicUsize::new(0);

unsafe extern "C" fn partial_listing_then_error(stream: *mut libc::DIR) -> *mut libc::dirent {
    if READDIR_CALLS.fetch_add(1, Ordering::SeqCst) == 0 {
        return unsafe { libc::readdir(stream) };
    }
    #[cfg(target_os = "macos")]
    unsafe {
        *libc::__error() = libc::EIO;
    }
    #[cfg(not(target_os = "macos"))]
    unsafe {
        *libc::__errno_location() = libc::EIO;
    }
    std::ptr::null_mut()
}

#[test]
fn readdir_error_after_a_partial_listing_fails_closed() {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let path = std::env::temp_dir().join(format!(
        "codex_monitor_directory_reader_{}_{}",
        std::process::id(),
        nonce
    ));
    fs::create_dir(&path).unwrap();
    fs::write(path.join("owned.log.br"), "entry").unwrap();
    let directory = File::open(&path).unwrap();
    READDIR_CALLS.store(0, Ordering::SeqCst);
    clear_errno();

    let error =
        MonitorLogDirectoryReader::names_with_readdir(&directory, partial_listing_then_error)
            .unwrap_err();

    assert_eq!(error.raw_os_error(), Some(libc::EIO));
    fs::remove_dir_all(path).unwrap();
}

thread_local! {
    static REUSED_ENTRY: UnsafeCell<libc::dirent> =
        const { UnsafeCell::new(unsafe { std::mem::zeroed() }) };
    static SERVED: Cell<usize> = const { Cell::new(0) };
    static LIMIT: Cell<usize> = const { Cell::new(0) };
}

/// Serves `LIMIT` entries named `entry-<n>` from one buffer that each call
/// overwrites, as `readdir` may, then the end of the directory.
unsafe extern "C" fn reused_buffer_listing(_stream: *mut libc::DIR) -> *mut libc::dirent {
    let served = SERVED.with(|served| {
        let count = served.get();
        served.set(count + 1);
        count
    });
    if served >= LIMIT.with(Cell::get) {
        return std::ptr::null_mut();
    }
    REUSED_ENTRY.with(|entry| {
        let entry = entry.get();
        let name = format!("entry-{served}\0");
        unsafe {
            std::ptr::copy_nonoverlapping(
                name.as_ptr().cast::<libc::c_char>(),
                (*entry).d_name.as_mut_ptr(),
                name.len(),
            );
        }
        entry
    })
}

fn listed_with_reused_buffer(entries: usize) -> std::io::Result<Vec<String>> {
    let path = std::env::temp_dir().join(format!(
        "codex_monitor_directory_reader_reused_{}_{}_{entries}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&path).unwrap();
    let directory = File::open(&path).unwrap();
    SERVED.with(|served| served.set(0));
    LIMIT.with(|limit| limit.set(entries));
    let result = MonitorLogDirectoryReader::names_with_readdir(&directory, reused_buffer_listing);
    fs::remove_dir_all(path).unwrap();
    result
}

#[test]
fn each_name_is_copied_before_the_buffer_is_reused() {
    assert_eq!(
        listed_with_reused_buffer(3).unwrap(),
        vec!["entry-0", "entry-1", "entry-2"]
    );
}

#[test]
fn a_listing_past_the_entry_bound_fails_closed() {
    let error = listed_with_reused_buffer(MAX_DIRECTORY_ENTRIES + 1).unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::InvalidData);
    assert_eq!(
        listed_with_reused_buffer(MAX_DIRECTORY_ENTRIES)
            .unwrap()
            .len(),
        MAX_DIRECTORY_ENTRIES
    );
}
