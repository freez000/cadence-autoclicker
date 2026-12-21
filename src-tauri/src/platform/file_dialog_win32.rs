use std::ffi::{c_void, OsString};
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::thread;

use windows::core::{GUID, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{ERROR_CANCELLED, HWND, RPC_E_CHANGED_MODE};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FileOpenDialog, FileSaveDialog, IFileOpenDialog, IFileSaveDialog, FOS_FILEMUSTEXIST,
    FOS_FORCEFILESYSTEM, FOS_NOCHANGEDIR, FOS_OVERWRITEPROMPT, FOS_PATHMUSTEXIST,
    SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::IsWindowVisible;

/// Distinct persistent folder memory per dialog category (Vista+ Explorer SetClientGuid).
pub const GUID_SEQ_DIALOG: GUID = GUID::from_u128(0x8a4c_6f10_5c3b_4d2a_9b81_1e7d_2a0c_0001);
pub const GUID_PROF_DIALOG: GUID = GUID::from_u128(0x8a4c_6f10_5c3b_4d2a_9b81_1e7d_2a0c_0002);

struct ComStaGuard {
    should_uninit: bool,
}

impl ComStaGuard {
    fn init() -> Result<Self, String> {
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
        if hr.is_ok() {
            Ok(Self {
                should_uninit: true,
            })
        } else if hr == RPC_E_CHANGED_MODE {
            Err("COM thread already initialized in incompatible mode".to_string())
        } else {
            Err(format!("CoInitializeEx failed: {:?}", hr))
        }
    }
}

impl Drop for ComStaGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            unsafe { CoUninitialize() };
        }
    }
}

struct CoTaskMemPwstr(PWSTR);

impl Drop for CoTaskMemPwstr {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CoTaskMemFree(Some(self.0 .0 as *const c_void)) };
        }
    }
}

/// Sanitizes a proposed file stem so Windows Save dialogs never reject illegal characters
/// or reserved device names.
pub fn sanitize_filename_stem(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*'))
        .collect();
    let trimmed = cleaned.trim().trim_end_matches(['.', ' ']);
    let limited: String = trimmed.chars().take(64).collect();
    if limited.is_empty() {
        return "cadence-export".to_string();
    }
    let upper = limited.to_ascii_uppercase();
    let is_reserved = matches!(
        upper.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    );
    if is_reserved {
        format!("{}-export", limited)
    } else {
        limited
    }
}

fn valid_owner(owner_hwnd: Option<isize>) -> Option<HWND> {
    owner_hwnd
        .map(|h| HWND(h as usize as *mut c_void))
        .filter(|&h| !h.0.is_null() && unsafe { IsWindowVisible(h).as_bool() })
}

pub fn pick_open_file(
    owner_hwnd: Option<isize>,
    title: &str,
    filters: &[(&str, &str)],
    client_guid: GUID,
) -> Result<Option<PathBuf>, String> {
    let title = title.to_string();
    let owned_filters: Vec<(String, String)> = filters
        .iter()
        .map(|(n, s)| ((*n).to_string(), (*s).to_string()))
        .collect();

    // Always run on a dedicated short-lived OS thread so STA COM init never collides with Tokio workers.
    let join = thread::Builder::new()
        .name("cadence-file-dialog".to_string())
        .spawn(move || -> Result<Option<PathBuf>, String> {
            // IMPORTANT: ComStaGuard MUST be declared before all COM interfaces so drop order
            // releases every COM object before CoUninitialize().
            let _com = ComStaGuard::init()?;

            let dialog: IFileOpenDialog = unsafe {
                CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)
                    .map_err(|e| format!("failed to create FileOpenDialog: {}", e))?
            };

            let hstrings: Vec<(HSTRING, HSTRING)> = owned_filters
                .iter()
                .map(|(n, s)| (HSTRING::from(n.as_str()), HSTRING::from(s.as_str())))
                .collect();
            let specs: Vec<COMDLG_FILTERSPEC> = hstrings
                .iter()
                .map(|(n, s)| COMDLG_FILTERSPEC {
                    pszName: PCWSTR(n.as_ptr()),
                    pszSpec: PCWSTR(s.as_ptr()),
                })
                .collect();

            unsafe {
                if !specs.is_empty() {
                    dialog
                        .SetFileTypes(&specs)
                        .map_err(|e| format!("SetFileTypes failed: {}", e))?;
                    dialog
                        .SetFileTypeIndex(1)
                        .map_err(|e| format!("SetFileTypeIndex failed: {}", e))?;
                }
                dialog
                    .SetTitle(&HSTRING::from(title.as_str()))
                    .map_err(|e| format!("SetTitle failed: {}", e))?;
                dialog
                    .SetClientGuid(&client_guid)
                    .map_err(|e| format!("SetClientGuid failed: {}", e))?;
                let opts = dialog
                    .GetOptions()
                    .map_err(|e| format!("GetOptions failed: {}", e))?;
                dialog
                    .SetOptions(
                        opts | FOS_FORCEFILESYSTEM
                            | FOS_FILEMUSTEXIST
                            | FOS_PATHMUSTEXIST
                            | FOS_NOCHANGEDIR,
                    )
                    .map_err(|e| format!("SetOptions failed: {}", e))?;

                match dialog.Show(valid_owner(owner_hwnd)) {
                    Ok(()) => {}
                    Err(e) if e.code() == ERROR_CANCELLED.to_hresult() => {
                        return Ok(None);
                    }
                    Err(e) => return Err(format!("open dialog failed: {}", e)),
                }

                let item = dialog
                    .GetResult()
                    .map_err(|e| format!("GetResult failed: {}", e))?;
                let raw = CoTaskMemPwstr(
                    item.GetDisplayName(SIGDN_FILESYSPATH)
                        .map_err(|e| format!("GetDisplayName failed: {}", e))?,
                );
                let path = PathBuf::from(OsString::from_wide(raw.0.as_wide()));
                Ok(Some(path))
            }
        })
        .map_err(|e| format!("failed to spawn file dialog thread: {}", e))?;

    join.join()
        .map_err(|_| "file dialog thread panicked".to_string())?
}

pub fn pick_save_file(
    owner_hwnd: Option<isize>,
    title: &str,
    default_name: &str,
    default_ext: &str,
    filters: &[(&str, &str)],
    client_guid: GUID,
) -> Result<Option<PathBuf>, String> {
    let title = title.to_string();
    let stem = sanitize_filename_stem(default_name);
    let default_ext = default_ext.trim_start_matches('.').to_string();
    let owned_filters: Vec<(String, String)> = filters
        .iter()
        .map(|(n, s)| ((*n).to_string(), (*s).to_string()))
        .collect();

    let join = thread::Builder::new()
        .name("cadence-file-dialog".to_string())
        .spawn(move || -> Result<Option<PathBuf>, String> {
            // IMPORTANT: ComStaGuard MUST be declared before all COM interfaces.
            let _com = ComStaGuard::init()?;

            let dialog: IFileSaveDialog = unsafe {
                CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)
                    .map_err(|e| format!("failed to create FileSaveDialog: {}", e))?
            };

            let hstrings: Vec<(HSTRING, HSTRING)> = owned_filters
                .iter()
                .map(|(n, s)| (HSTRING::from(n.as_str()), HSTRING::from(s.as_str())))
                .collect();
            let specs: Vec<COMDLG_FILTERSPEC> = hstrings
                .iter()
                .map(|(n, s)| COMDLG_FILTERSPEC {
                    pszName: PCWSTR(n.as_ptr()),
                    pszSpec: PCWSTR(s.as_ptr()),
                })
                .collect();

            unsafe {
                if !specs.is_empty() {
                    dialog
                        .SetFileTypes(&specs)
                        .map_err(|e| format!("SetFileTypes failed: {}", e))?;
                    dialog
                        .SetFileTypeIndex(1)
                        .map_err(|e| format!("SetFileTypeIndex failed: {}", e))?;
                }
                dialog
                    .SetTitle(&HSTRING::from(title.as_str()))
                    .map_err(|e| format!("SetTitle failed: {}", e))?;
                dialog
                    .SetClientGuid(&client_guid)
                    .map_err(|e| format!("SetClientGuid failed: {}", e))?;
                let opts = dialog
                    .GetOptions()
                    .map_err(|e| format!("GetOptions failed: {}", e))?;
                dialog
                    .SetOptions(
                        opts | FOS_FORCEFILESYSTEM
                            | FOS_OVERWRITEPROMPT
                            | FOS_PATHMUSTEXIST
                            | FOS_NOCHANGEDIR,
                    )
                    .map_err(|e| format!("SetOptions failed: {}", e))?;
                dialog
                    .SetDefaultExtension(&HSTRING::from(default_ext.as_str()))
                    .map_err(|e| format!("SetDefaultExtension failed: {}", e))?;
                dialog
                    .SetFileName(&HSTRING::from(stem.as_str()))
                    .map_err(|e| format!("SetFileName failed: {}", e))?;

                match dialog.Show(valid_owner(owner_hwnd)) {
                    Ok(()) => {}
                    Err(e) if e.code() == ERROR_CANCELLED.to_hresult() => {
                        return Ok(None);
                    }
                    Err(e) => return Err(format!("save dialog failed: {}", e)),
                }

                let item = dialog
                    .GetResult()
                    .map_err(|e| format!("GetResult failed: {}", e))?;
                let raw = CoTaskMemPwstr(
                    item.GetDisplayName(SIGDN_FILESYSPATH)
                        .map_err(|e| format!("GetDisplayName failed: {}", e))?,
                );
                let path = PathBuf::from(OsString::from_wide(raw.0.as_wide()));
                Ok(Some(path))
            }
        })
        .map_err(|e| format!("failed to spawn file dialog thread: {}", e))?;

    join.join()
        .map_err(|_| "file dialog thread panicked".to_string())?
}

#[cfg(test)]
mod tests {
    use super::sanitize_filename_stem;

    #[test]
    fn sanitizes_illegal_and_reserved_filenames() {
        assert_eq!(sanitize_filename_stem("my:combo/1*?. "), "mycombo1");
        assert_eq!(sanitize_filename_stem("   ...  "), "cadence-export");
        assert_eq!(sanitize_filename_stem("con"), "con-export");
        assert_eq!(sanitize_filename_stem("LPT1"), "LPT1-export");
        assert_eq!(sanitize_filename_stem("Sequence 1"), "Sequence 1");
    }
}
