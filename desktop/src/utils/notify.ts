import {
  isPermissionGranted,
  sendNotification,
} from "@tauri-apps/plugin-notification";
import { isDesktop } from "@/platform";

/// Tell the user about something that happened while the window may be
/// hidden (tray or global-shortcut actions). Silent when notifications were
/// never allowed: the settings page is where that permission is requested.
export async function notifyInBackground(title: string, body: string) {
  if (!isDesktop) return;
  try {
    if (await isPermissionGranted()) sendNotification({ title, body });
  } catch {
    /* Notifications are best-effort. */
  }
}
