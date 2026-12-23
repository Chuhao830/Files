//! Windows' classic color picker. The Files settings expose hex input separately;
//! this gives users the native RGB/HSV picker and custom-color grid.

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::ColorDialogs::{
    CC_FULLOPEN, CC_RGBINIT, CHOOSECOLORW, ChooseColorW,
};
use windows::core::Error;

/// Opens the modal color dialog. `Ok(None)` means the user canceled.
pub fn pick_color(
    owner: HWND,
    red: u8,
    green: u8,
    blue: u8,
) -> Result<Option<(u8, u8, u8)>, Error> {
    // COLORREF stores BGR in its low three bytes.
    let initial = u32::from_le_bytes([red, green, blue, 0]);
    let mut custom_colors = [initial; 16];

    let mut choose = CHOOSECOLORW {
        lStructSize: std::mem::size_of::<CHOOSECOLORW>() as u32,
        hwndOwner: owner,
        hInstance: Default::default(),
        rgbResult: windows::Win32::Graphics::Gdi::COLORREF(initial),
        lpCustColors: custom_colors.as_mut_ptr(),
        Flags: CC_RGBINIT | CC_FULLOPEN,
        lCustData: Default::default(),
        lpfnHook: None,
        lpTemplateName: windows::core::PCWSTR::null(),
    };

    // The common dialog runs its own modal message loop. A false result is
    // cancellation when no extended common-dialog error is pending.
    if unsafe { ChooseColorW(&mut choose) }.as_bool() {
        let color = choose.rgbResult.0;
        Ok(Some((
            (color & 0xFF) as u8,
            ((color >> 8) & 0xFF) as u8,
            ((color >> 16) & 0xFF) as u8,
        )))
    } else {
        Ok(None)
    }
}
