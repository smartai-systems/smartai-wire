#[cfg(windows)]
fn save(owner: isize, xml: &str) -> Result<bool, String> {
    use std::io::Write;
    use std::os::windows::ffi::OsStringExt;
    use std::path::PathBuf;
    use windows_sys::Win32::UI::Controls::Dialogs::*;
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<_>>();
    let filter = wide("OPML subscriptions (*.opml)\0*.opml\0");
    let extension = wide("opml");
    let initial = wide("SmartAI Wire feeds.opml");
    let mut file = vec![0u16; 32768];
    file[..initial.len()].copy_from_slice(&initial);
    let mut dialog = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner as _,
        lpstrFilter: filter.as_ptr(),
        nFilterIndex: 1,
        lpstrFile: file.as_mut_ptr(),
        nMaxFile: file.len() as u32,
        lpstrDefExt: extension.as_ptr(),
        Flags: OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_EXPLORER,
        ..Default::default()
    };
    // The Win32 dialog borrows the UTF-16 buffers for this blocking call only.
    if unsafe { GetSaveFileNameW(&mut dialog) } == 0 {
        return if unsafe { CommDlgExtendedError() } == 0 {
            Ok(false)
        } else {
            Err("Windows could not open the Save As dialog.".into())
        };
    }
    let end = file
        .iter()
        .position(|c| *c == 0)
        .ok_or("Invalid file name.")?;
    let path = PathBuf::from(std::ffi::OsString::from_wide(&file[..end]));
    if !path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("opml"))
    {
        return Err("Choose a file ending in .opml.".into());
    }
    let mut temp = tempfile::NamedTempFile::new_in(path.parent().ok_or("Choose a folder.")?)
        .map_err(|e| e.to_string())?;
    temp.write_all(xml.as_bytes())
        .and_then(|()| temp.as_file().sync_all())
        .map_err(|e| e.to_string())?;
    temp.persist(path).map_err(|e| e.error.to_string())?;
    Ok(true)
}

#[tauri::command]
pub async fn save_opml(window: tauri::Window, xml: String) -> Result<bool, String> {
    crate::content::opml(&xml)?;
    #[cfg(windows)]
    {
        let owner = window.hwnd().map_err(|e| e.to_string())?.0 as isize;
        tauri::async_runtime::spawn_blocking(move || save(owner, &xml))
            .await
            .map_err(|e| e.to_string())?
    }
    #[cfg(not(windows))]
    {
        let _ = window;
        Err("Native export is available on Windows.".into())
    }
}
