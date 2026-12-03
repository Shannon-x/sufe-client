import { i18n } from "@/i18n";
import type { toast } from "vue-sonner";
import type { DialogApi } from "naive-ui";
import { check } from "@tauri-apps/plugin-updater";
import { relaunch } from "@tauri-apps/plugin-process";
import { isDesktop } from "@/platform";

interface UpdatePrompt {
  dialog: DialogApi;
  message: Pick<typeof toast, "info" | "success" | "error">;
  describe: (error: unknown) => string;
  /// Called before installing so an update never replaces the app while a
  /// tunnel or system proxy is still active.
  disconnect: () => Promise<void>;
  /// Startup checks stay quiet unless there is something to install; a
  /// check the user asked for always answers.
  silent: boolean;
}

/// Ask the update server for a newer signed build and offer to install it.
/// Resolves to whether an update was offered.
export async function offerUpdate(ctx: UpdatePrompt): Promise<boolean> {
  if (!isDesktop) {
    if (!ctx.silent) ctx.message.info(i18n.global.t('ui.updater.updateDesktop'));
    return false;
  }
  try {
    const available = await check();
    if (!available) {
      if (!ctx.silent) ctx.message.success(i18n.global.t('ui.updater.upToDateVersion'));
      return false;
    }
    ctx.dialog.info({
      title: i18n.global.t('ui.updater.updateFound') + available.version,
      content: available.body || i18n.global.t('ui.updater.restartHelp'),
      positiveText: i18n.global.t('ui.updater.installRestart'),
      negativeText: i18n.global.t('ui.updater.remindLater'),
      onPositiveClick: async () => {
        try {
          await ctx.disconnect();
          await available.downloadAndInstall();
          await relaunch();
        } catch (e) {
          ctx.message.error(ctx.describe(e));
          return false;
        }
      },
    });
    return true;
  } catch (e) {
    if (!ctx.silent) ctx.message.error(ctx.describe(e));
    return false;
  }
}
