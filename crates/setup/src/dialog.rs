//! The few windows of the installer: Windows' own task dialog.
use setup::Action;
use windows::core::{w, BOOL, HSTRING, PCWSTR};
use windows::Win32::Globalization::GetUserDefaultUILanguage;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const TITLE: PCWSTR = w!("Windows Shell");

pub fn vietnamese() -> bool {
    // The low ten bits name the language; 0x2A is Vietnamese.
    unsafe { GetUserDefaultUILanguage() & 0x3ff == 0x2a }
}

/// What to do, and whether folders are to open with Files. `None` to close.
pub fn choose(vi: bool, ticked: bool) -> Option<(Action, bool)> {
    let pick = |v: &str, e: &str| HSTRING::from(if vi { v } else { e });
    let heading = pick("Cài đặt Windows Shell", "Windows Shell Setup");
    let content =
        pick("Cài cho riêng tài khoản này, không cần quyền quản trị. Gỡ được bất cứ lúc nào.", "Installs for this account only, without administrator rights. It can be removed at any time.");
    let check = pick("Mở thư mục bằng Tệp", "Open folders with Files");
    let (install, uninstall, close) = (pick("Cài đặt", "Install"), pick("Gỡ cài đặt", "Uninstall"), pick("Đóng", "Close"));
    let buttons = [
        TASKDIALOG_BUTTON { nButtonID: 100, pszButtonText: PCWSTR(install.as_ptr()) },
        TASKDIALOG_BUTTON { nButtonID: 101, pszButtonText: PCWSTR(uninstall.as_ptr()) },
        TASKDIALOG_BUTTON { nButtonID: IDCANCEL.0, pszButtonText: PCWSTR(close.as_ptr()) },
    ];
    let config = TASKDIALOGCONFIG {
        cbSize: size_of::<TASKDIALOGCONFIG>() as u32,
        dwFlags: TDF_ALLOW_DIALOG_CANCELLATION | if ticked { TDF_VERIFICATION_FLAG_CHECKED } else { TASKDIALOG_FLAGS(0) },
        pszWindowTitle: TITLE,
        pszMainInstruction: PCWSTR(heading.as_ptr()),
        pszContent: PCWSTR(content.as_ptr()),
        pszVerificationText: PCWSTR(check.as_ptr()),
        cButtons: buttons.len() as u32,
        pButtons: buttons.as_ptr(),
        nDefaultButton: 100,
        ..Default::default()
    };
    let (mut button, mut checked) = (0, BOOL(0));
    unsafe { TaskDialogIndirect(&config, Some(&mut button), None, Some(&mut checked)) }.ok()?;
    let action = match button {
        100 => Action::Install,
        101 => Action::Uninstall,
        _ => return None,
    };
    Some((action, checked.as_bool()))
}

pub fn confirm_uninstall(vi: bool) -> bool {
    let text = if vi { w!("Gỡ Windows Shell khỏi máy? Cài đặt của bạn được giữ lại.") } else { w!("Remove Windows Shell? Your settings are kept.") };
    unsafe { MessageBoxW(None, text, TITLE, MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2 | MB_SETFOREGROUND) == IDYES }
}

pub fn tell(text: &str, failed: bool) {
    let icon = if failed { MB_ICONERROR } else { MB_ICONINFORMATION };
    unsafe {
        MessageBoxW(None, &HSTRING::from(text), TITLE, MB_OK | icon | MB_SETFOREGROUND);
    }
}
