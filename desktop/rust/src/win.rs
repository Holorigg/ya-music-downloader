use std::ptr::{null, null_mut};
use windows_sys::Win32::NetworkManagement::WiFi::*;
pub fn wifi() -> bool {
    // WLAN owns the variable-length interface array until WlanFreeMemory.
    unsafe {
        let mut version = 0;
        let mut handle = null_mut();
        let mut list = null_mut();
        if WlanOpenHandle(2, null(), &mut version, &mut handle) != 0 {
            return false;
        }
        let mut connected = false;
        if WlanEnumInterfaces(handle, null(), &mut list) == 0 && !list.is_null() {
            let start = std::ptr::addr_of!((*list).InterfaceInfo).cast::<WLAN_INTERFACE_INFO>();
            connected = (0..(*list).dwNumberOfItems as usize)
                .any(|i| (*start.add(i)).isState == wlan_interface_state_connected);
            WlanFreeMemory(list.cast());
        }
        WlanCloseHandle(handle, null());
        connected
    }
}
pub fn tint(path: &std::path::Path) -> Option<u32> {
    let im = image::load_from_memory(&std::fs::read(path).ok()?)
        .ok()?
        .thumbnail(24, 24)
        .to_rgb8();
    let mut sum = [0.; 3];
    let mut weight = 0.;
    for p in im.pixels() {
        let w = 1. + (*p.0.iter().max()? as f32 - *p.0.iter().min()? as f32).powi(2);
        for i in 0..3 {
            sum[i] += p[i] as f32 * w
        }
        weight += w;
    }
    Some(
        sum.into_iter()
            .fold(0, |n, c| (n << 8) | ((c / weight) as u32)),
    )
}
pub fn tray() -> Option<tray_icon::TrayIcon> {
    use tray_icon::{
        menu::{Menu, MenuItem},
        Icon, TrayIconBuilder,
    };
    let menu = Menu::new();
    for (id, label) in [
        ("show", "Открыть окно"),
        ("previous", "Предыдущая песня"),
        ("toggle", "Пауза / Продолжить"),
        ("next", "Следующая песня"),
        ("sync", "Синхронизировать"),
        ("stop", "Остановить синхронизацию"),
        ("quit", "Выйти"),
    ] {
        menu.append(&MenuItem::with_id(id, label, true, None))
            .ok()?;
    }
    TrayIconBuilder::new()
        .with_tooltip("Моя музыка")
        .with_icon(Icon::from_resource(1, Some((32, 32))).ok()?)
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .build()
        .ok()
}
pub fn tray_action() -> Option<String> {
    use tray_icon::{menu::MenuEvent, MouseButton, MouseButtonState, TrayIconEvent};
    if let Ok(e) = MenuEvent::receiver().try_recv() {
        return Some(e.id.0);
    }
    while let Ok(e) = TrayIconEvent::receiver().try_recv() {
        if matches!(
            e,
            TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            }
        ) {
            return Some("show".into());
        }
    }
    None
}
