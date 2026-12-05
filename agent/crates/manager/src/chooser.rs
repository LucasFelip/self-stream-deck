//! The Windows file chooser for adding programs. It runs on a thread of its own: the window keeps drawing while it is open.
use windows::core::{w, HRESULT};
use windows::Win32::Foundation::{ERROR_CANCELLED, HWND};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FileOpenDialog, IFileOpenDialog, FOS_ALLOWMULTISELECT, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM,
    FOS_NODEREFERENCELINKS, SIGDN_FILESYSPATH,
};

/// The programs and shortcuts the person chose, as complete paths; none if they gave up. `owner` is the window the chooser belongs to.
pub fn choose_programs(owner: isize) -> windows::core::Result<Vec<String>> {
    // SAFETY: this thread initializes COM for itself and every COM object is dropped before it is uninitialized; the strings given to
    // the dialog are constants, and the ones it returns are copied and then freed with the allocator that made them.
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).ok()?;
        let chosen = ask(HWND(owner as *mut _));
        CoUninitialize();
        chosen
    }
}

/// # Safety
/// COM must be initialized on this thread.
unsafe fn ask(owner: HWND) -> windows::core::Result<Vec<String>> {
    // SAFETY: see `choose_programs`.
    unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        // a chosen shortcut is the shortcut, not what it points at
        dialog.SetOptions(
            dialog.GetOptions()?
                | FOS_ALLOWMULTISELECT
                | FOS_FILEMUSTEXIST
                | FOS_FORCEFILESYSTEM
                | FOS_NODEREFERENCELINKS,
        )?;
        dialog.SetFileTypes(&[COMDLG_FILTERSPEC {
            pszName: w!("Programas e atalhos"),
            pszSpec: w!("*.exe;*.lnk"),
        }])?;
        dialog.SetTitle(w!("Adicionar app"))?;
        if let Err(problem) = dialog.Show(owner) {
            return if problem.code() == HRESULT::from_win32(ERROR_CANCELLED.0) {
                Ok(Vec::new())
            } else {
                Err(problem)
            };
        }
        let results = dialog.GetResults()?;
        let mut paths = Vec::new();
        for index in 0..results.GetCount()? {
            let name = results
                .GetItemAt(index)?
                .GetDisplayName(SIGDN_FILESYSPATH)?;
            if let Ok(path) = name.to_string() {
                paths.push(path);
            }
            CoTaskMemFree(Some(name.as_ptr().cast()));
        }
        Ok(paths)
    }
}
