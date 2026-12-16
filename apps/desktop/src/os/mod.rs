//! Desktop-only integration: the things only a Windows app has (system media controls).
//! Nothing here changes how any page looks.

pub mod disk;
pub mod smtc;

/// Gives the calling thread Windows' scheduling for audio (MMCSS), for as long as it lives.
pub fn audio_thread() {
    #[cfg(windows)]
    {
        use windows::Win32::System::Threading::AvSetMmThreadCharacteristicsW;
        let mut index = 0;
        // SAFETY: the name is a static string and `index` outlives the call. The handle is not
        // kept: Windows takes the priority back when the thread ends.
        if let Err(e) =
            unsafe { AvSetMmThreadCharacteristicsW(windows::core::w!("Audio"), &mut index) }
        {
            crate::diary::note(&format!("no audio priority: {e}"));
        }
    }
}
