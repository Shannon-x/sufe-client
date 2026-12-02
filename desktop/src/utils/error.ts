import { isCommandError, type CommandError } from "@/types";

export function formatError(err: unknown, t: (k: string, v?: any) => string): string {
  if (isCommandError(err)) {
    const e = err as CommandError;
    switch (e.kind) {
      case "desktop_required":
        return t("ui.app.desktopRequired");
      case "preview_only":
        return t("ui.app.previewOnly");
      case "network":
        return t("errors.network");
      case "unauthorized":
        return t("errors.unauthorized");
      case "api":
        return t("errors.api", { message: e.message });
      default:
        return t("errors.other", { message: e.message });
    }
  }
  if (err instanceof Error) return err.message;
  return String(err);
}
