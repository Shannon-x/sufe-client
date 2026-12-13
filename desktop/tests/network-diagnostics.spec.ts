import { expect, test } from "@playwright/test";

const base = process.env.SUFE_TEST_URL || "http://127.0.0.1:1420";

test("network preferences validate the port and persist until the next connection", async ({
  page,
}) => {
  await page.addInitScript(() =>
    localStorage.setItem("sufe.tunnelMode", "system_proxy"),
  );
  await page.goto(`${base}/?preview=1#/settings`);
  const port = page.getByLabel("本地代理端口");
  const save = page.getByRole("button", { name: "保存网络设置" });
  await port.fill("80");
  await save.click();
  await expect(
    page.getByText("请输入 1024–65535 的整数，或留空自动分配。"),
  ).toBeVisible();
  await port.fill("17890");
  await page.getByRole("switch", { name: "局域网共享" }).click();
  await page.getByLabel("系统代理排除域名").fill("*.example.com");
  await save.click();
  await expect(page.getByText("已保存，下次连接时生效。")).toBeVisible();
  await page.evaluate(() => {
    location.hash = "/";
  });
  await expect(
    page.getByRole("button", { name: "立即连接", exact: true }),
  ).toBeVisible();
  await page.evaluate(() => {
    location.hash = "/settings";
  });
  await expect(port).toHaveValue("17890");
  await expect(
    page.getByRole("switch", { name: "局域网共享" }),
  ).toHaveAttribute("aria-checked", "true");
  await expect(page.getByLabel("系统代理排除域名")).toHaveValue(
    "*.example.com",
  );
});

test("network diagnostics distinguish HTTP failure and invalidate results on route changes", async ({
  page,
}) => {
  await page.goto(`${base}/?preview=1#/settings`);
  const panel = page.locator(".network-diagnostics");
  await expect(panel).toContainText("192.0.2.42");
  await panel.getByRole("button", { name: "检测当前网络" }).click();
  await expect(panel).toContainText("可访问 · 200");
  await expect(panel).toContainText("访问受限 · 403");
  await expect(panel.getByText("未收到响应", { exact: true })).toBeVisible();
  // The diagnostics live in Settings, so the connection changes underneath
  // them the way it does from the tray: without leaving the page.
  await page.evaluate(() =>
    window.dispatchEvent(new CustomEvent("tray://connect", { detail: {} })),
  );
  await expect(page.locator(".connection-label")).toHaveText("已连接");
  await expect(panel).not.toContainText("192.0.2.42");

  await expect(panel).toContainText("203.0.113.8");
});
