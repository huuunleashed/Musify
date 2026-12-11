//! How much room the disk has: the figure the "Đã tải" tab sets beside what the downloads take
//! (the web shows what the browser's quota has left, `máy còn cho phép`).

use std::path::Path;

/// Bytes the current user may still write to the disk `path` is on, or `None` when Windows
/// will not say. The folder need not exist yet: the nearest one above it that does is asked.
#[cfg(windows)]
pub fn free_bytes(path: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    use windows::core::PCWSTR;

    let existing = path.ancestors().find(|p| p.exists())?;
    let wide: Vec<u16> = existing
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut free = 0u64;
    // SAFETY: `wide` is a NUL-terminated path that outlives the call, and `free` is a live u64.
    unsafe { GetDiskFreeSpaceExW(PCWSTR(wide.as_ptr()), Some(&mut free), None, None) }.ok()?;
    Some(free)
}

#[cfg(not(windows))]
pub fn free_bytes(_: &Path) -> Option<u64> {
    None
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn the_temp_folder_has_room_and_a_folder_not_made_yet_is_asked_through_its_parent() {
        let temp = std::env::temp_dir();
        assert!(free_bytes(&temp).is_some_and(|n| n > 0));
        assert_eq!(
            free_bytes(&temp.join("musify-not-made-yet").join("downloads")),
            free_bytes(&temp)
        );
    }
}
