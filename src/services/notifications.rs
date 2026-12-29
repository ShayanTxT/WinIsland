//! Live Windows Toast notification watcher via WinRT UserNotificationListener.

use crate::state::{ToastItem, WorkerEvent};
use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};
use windows::UI::Notifications::Management::{
    UserNotificationListener, UserNotificationListenerAccessStatus,
};
use windows::UI::Notifications::{KnownNotificationBindings, NotificationKinds};
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::w;

pub fn open_notification_settings() {
    unsafe {
        let _ = ShellExecuteW(
            None,
            w!("open"),
            w!("ms-settings:privacy-notifications"),
            None,
            None,
            SW_SHOWNORMAL,
        );
    }
}

pub fn spawn_notification_worker(
    running: Arc<AtomicBool>,
    dismiss_rx: Receiver<u32>,
    tx: Sender<WorkerEvent>,
    on_wake: impl Fn() + Send + Sync + 'static,
) {
    std::thread::Builder::new()
        .name("winisland-notif".into())
        .spawn(move || {
            unsafe {
                let _ = RoInitialize(RO_INIT_MULTITHREADED);
            }
            let listener = UserNotificationListener::Current().ok();
            let mut access_requested = false;
            let mut seen_ids: HashSet<u32> = HashSet::new();
            let mut initialized = false;
            let mut last_poll = Instant::now() - Duration::from_secs(10);

            while running.load(Ordering::Relaxed) {
                while let Ok(nid) = dismiss_rx.try_recv() {
                    if let Some(ref l) = listener {
                        let _ = l.RemoveNotification(nid);
                    }
                }

                let now = Instant::now();
                if now.duration_since(last_poll) >= Duration::from_millis(2200) {
                    last_poll = now;
                    if let Some(ref l) = listener {
                        let status = if !access_requested {
                            access_requested = true;
                            l.RequestAccessAsync()
                                .ok()
                                .and_then(|op| op.join().ok())
                                .unwrap_or_else(|| l.GetAccessStatus().unwrap_or(UserNotificationListenerAccessStatus::Unspecified))
                        } else {
                            l.GetAccessStatus()
                                .unwrap_or(UserNotificationListenerAccessStatus::Unspecified)
                        };

                        let access_str = match status {
                            UserNotificationListenerAccessStatus::Allowed => "Allowed",
                            UserNotificationListenerAccessStatus::Denied => "Denied",
                            _ => "Unspecified",
                        };

                        let mut items = Vec::new();
                        if status == UserNotificationListenerAccessStatus::Allowed
                            && let Ok(op) = l.GetNotificationsAsync(NotificationKinds::Toast)
                            && let Ok(list) = op.join()
                        {
                            for n in list {
                                let id = n.Id().unwrap_or(0);
                                let app = n
                                    .AppInfo()
                                    .ok()
                                    .and_then(|ai| ai.DisplayInfo().ok())
                                    .and_then(|di| di.DisplayName().ok())
                                    .map(|h| h.to_string_lossy())
                                    .filter(|s| !s.is_empty())
                                    .unwrap_or_else(|| "System".into());

                                let mut title = String::new();
                                let mut body_parts = Vec::new();
                                if let Ok(notif) = n.Notification()
                                    && let Ok(vis) = notif.Visual()
                                    && let Ok(tmpl) = KnownNotificationBindings::ToastGeneric()
                                    && let Ok(binding) = vis.GetBinding(&tmpl)
                                    && let Ok(texts) = binding.GetTextElements()
                                {
                                    for t in texts {
                                        let s = t
                                            .Text()
                                            .map(|h| h.to_string_lossy())
                                            .unwrap_or_default()
                                            .trim()
                                            .to_string();
                                        if s.is_empty() {
                                            continue;
                                        }
                                        if title.is_empty() {
                                            title = s;
                                        } else {
                                            body_parts.push(s);
                                        }
                                    }
                                }
                                let ts_ms = n
                                    .CreationTime()
                                    .map(|dt| (dt.universal_time - 116_444_736_000_000_000) / 10_000)
                                    .unwrap_or(0);
                                items.push(ToastItem {
                                    id,
                                    app,
                                    title,
                                    body: body_parts.join(" • "),
                                    ts_ms,
                                });
                            }
                        }

                        items.sort_by(|a, b| b.ts_ms.cmp(&a.ts_ms).then_with(|| b.id.cmp(&a.id)));
                        let cur_ids: HashSet<u32> = items.iter().map(|x| x.id).collect();
                        if !initialized {
                            seen_ids = cur_ids;
                            initialized = true;
                        } else {
                            let newest = items.iter().find(|x| !seen_ids.contains(&x.id)).cloned();
                            seen_ids.extend(cur_ids);
                            if let Some(new_it) = newest {
                                let _ = tx.send(WorkerEvent::NewNotification(new_it));
                            }
                        }
                        let _ = tx.send(WorkerEvent::NotificationsUpdated {
                            items,
                            access: access_str.into(),
                        });
                        on_wake();
                    }
                }
                std::thread::sleep(Duration::from_millis(160));
            }
            unsafe {
                RoUninitialize();
            }
        })
        .ok();
}
