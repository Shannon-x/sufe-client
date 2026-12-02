import type { DialogApi, MessageApi } from "naive-ui";
import { check } from "@tauri-apps/plugin-updater";
import { relaunch } from "@tauri-apps/plugin-process";
import { isDesktop } from "@/platform";

interface UpdatePrompt {
  dialog: DialogApi;
  message: MessageApi;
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
    if (!ctx.silent) ctx.message.info("请在桌面客户端中检查更新");
    return false;
  }
  try {
    const available = await check();
    if (!available) {
      if (!ctx.silent) ctx.message.success("当前已经是最新版本");
      return false;
    }
    ctx.dialog.info({
      title: "发现新版本 " + available.version,
      content: available.body || "安装更新后将重新启动客户端。",
      positiveText: "安装并重启",
      negativeText: "稍后",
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
