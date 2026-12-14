import { expect, test } from "@playwright/test";

const base = process.env.SUFE_TEST_URL || "http://127.0.0.1:1420";

// The map engine needs WebGL. A runner without it gets the static fallback,
// which shows and selects the same places, so both kinds of pin are accepted.
test("the home map shows one pin per place and a pin selects a line there", async ({ page }) => {
  const failures: string[] = [];
  page.on("pageerror", (e) => failures.push(e.message));
  await page.goto(base + "/?preview=1#/");
  const map = page.getByRole("figure", { name: "根据订阅节点名称标示的大致地区分布" });
  // Eight sample lines, two of them in Hong Kong.
  await expect(map.locator(".node-pin, .static-station")).toHaveCount(7);
  await expect(page.locator(".selected-node")).toContainText("香港 · 优选 01");
  await expect(map.getByRole("button", { name: "香港", exact: true })).toHaveAttribute("aria-pressed", "true");

  await map.getByRole("button", { name: "新加坡", exact: true }).click();
  await expect(page.locator(".selected-node")).toContainText("新加坡 · 狮城 01");
  await expect(page.getByText("将在连接时使用此线路")).toBeVisible();
  await expect(map.getByRole("button", { name: "新加坡", exact: true })).toHaveAttribute("aria-pressed", "true");
  await expect(page.getByText("尚未连接", { exact: true })).toBeVisible();
  expect(failures).toEqual([]);
});

test("the sidebar lists the everyday pages and diagnostics live under Settings", async ({ page }) => {
  await page.goto(base + "/?preview=1#/connections");
  await expect(page).toHaveURL(/#\/$/);
  await expect(page.getByRole("navigation", { name: "主导航" }).getByRole("link")).toHaveText([
    "首页", "节点", "套餐", "订单", "分流规则", "账户", "帮助",
  ]);
  await page.getByRole("link", { name: "设置", exact: true }).click();
  await page.getByRole("button", { name: "诊断", exact: true }).click();
  await expect(page.getByRole("heading", { name: "网络检测" })).toBeInViewport();
  await page.getByRole("link", { name: "查看运行日志" }).click();
  await expect(page).toHaveURL(/#\/logs$/);
  await expect(page.getByRole("heading", { name: "运行日志" })).toBeVisible();
  await page.locator(".back-link").click();
  await expect(page).toHaveURL(/#\/settings$/);
});
