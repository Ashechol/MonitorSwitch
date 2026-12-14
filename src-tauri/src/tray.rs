use crate::config::TrayClickAction;
use crate::controller::SwitchController;
use crate::show_main_window;
use std::sync::Arc;
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::AppHandle;

pub const TRAY_ID: &str = "monitorswitch-tray";

pub fn setup_tray(app: &AppHandle, controller: Arc<SwitchController>) -> tauri::Result<()> {
    let status_item = MenuItem::with_id(app, "status", "MonitorSwitch · 就绪", false, None::<&str>)?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let to_mac = MenuItem::with_id(app, "to_mac", "切换到 Mac", true, None::<&str>)?;
    let to_win = MenuItem::with_id(app, "to_win", "切换到 Windows", true, None::<&str>)?;
    let toggle = MenuItem::with_id(app, "toggle", "一键切换", true, None::<&str>)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let open_panel = MenuItem::with_id(app, "open_panel", "打开控制面板", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "退出 MonitorSwitch", true, None::<&str>)?;

    let menu = Menu::with_items(
        app,
        &[
            &status_item,
            &sep1,
            &to_mac,
            &to_win,
            &toggle,
            &sep2,
            &open_panel,
            &quit,
        ],
    )?;

    #[cfg(target_os = "macos")]
    let icon_bytes: &[u8] = include_bytes!("../icons/tray-template.png");
    #[cfg(not(target_os = "macos"))]
    let icon_bytes: &[u8] = include_bytes!("../icons/tray-icon.png");

    let tray_icon_img = Image::from_bytes(icon_bytes)
        .or_else(|_| {
            app.default_window_icon()
                .cloned()
                .ok_or_else(|| tauri::Error::AssetNotFound("tray icon".into()))
        })?;

    let ctrl_menu = controller.clone();
    let ctrl_click = controller.clone();

    #[cfg(target_os = "macos")]
    let builder = TrayIconBuilder::with_id(TRAY_ID).icon_templated(tray_icon_img);
    #[cfg(not(target_os = "macos"))]
    let builder = TrayIconBuilder::with_id(TRAY_ID).icon(tray_icon_img);

    let builder = builder
        .tooltip("MonitorSwitch")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, event| {
            let id = event.id().as_ref();
            match id {
                "to_mac" => {
                    let c = ctrl_menu.clone();
                    let h = app.clone();
                    tauri::async_runtime::spawn(async move {
                        let res = c.switch_to_mac("tray").await;
                        crate::maybe_notify(&h, &c, "MonitorSwitch", &res.message);
                    });
                }
                "to_win" => {
                    let c = ctrl_menu.clone();
                    let h = app.clone();
                    tauri::async_runtime::spawn(async move {
                        let res = c.switch_to_win(true, "tray").await;
                        crate::maybe_notify(&h, &c, "MonitorSwitch", &res.message);
                    });
                }
                "toggle" => {
                    let c = ctrl_menu.clone();
                    let h = app.clone();
                    tauri::async_runtime::spawn(async move {
                        let res = c.toggle("tray").await;
                        crate::maybe_notify(&h, &c, "MonitorSwitch", &res.message);
                    });
                }
                "open_panel" => {
                    show_main_window(app);
                }
                "quit" => {
                    app.exit(0);
                }
                _ => {}
            }
        })
        .on_tray_icon_event(move |tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle();
                let cfg = ctrl_click.get_config();
                match cfg.tray_click_action {
                    TrayClickAction::OpenWindow => show_main_window(app),
                    TrayClickAction::Toggle => {
                        let c = ctrl_click.clone();
                        let h = app.clone();
                        tauri::async_runtime::spawn(async move {
                            let res = c.toggle("tray_click").await;
                            crate::maybe_notify(&h, &c, "MonitorSwitch", &res.message);
                        });
                    }
                }
            }
        });

    builder.build(app)?;
    Ok(())
}

pub fn update_tray_tooltip(app: &AppHandle, controller: &SwitchController) {
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let cfg = controller.get_config();
        let status = controller.local_status(false);
        let mode_label = match status.mode.as_str() {
            "dual" => "Windows 双屏",
            "single" => "Windows 单屏 (Mac 使用共用屏)",
            "mac" => "Mac 已连接共用屏",
            _ => "就绪",
        };
        let tip = format!("MonitorSwitch · {} (:{})", mode_label, cfg.listen_port);
        let _ = tray.set_tooltip(Some(&tip));
    }
}
