import { expect, test } from "@playwright/test";

const base = process.env.SUFE_TEST_URL || "http://127.0.0.1:1420";

test("compact navigation supports keyboard dismissal, navigation and resize", async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 600 });
  await page.goto(base + "/?preview=1#/");
  const toggle = page.getByRole("button", { name: "打开导航" });
  const menu = page.getByRole("dialog", { name: "主导航" });
  await toggle.click();
  await expect(menu.getByRole("button", { name: "关闭导航" })).toBeFocused();
  await page.keyboard.press("Shift+Tab");
  await expect(menu.getByRole("button", { name: "退出登录" })).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(toggle).toBeFocused();
  await expect(page.getByRole("navigation", { name: "主导航" })).toHaveCount(0);

  await toggle.click();
  await menu.getByRole("link", { name: "节点", exact: true }).click();
  await expect(page).toHaveURL(/#\/nodes$/);
  await expect(page.getByRole("main")).toBeFocused();
  await toggle.click();
  await page.setViewportSize({ width: 1280, height: 720 });
  await expect(menu).toHaveCount(0);
  await expect(page.getByRole("navigation", { name: "主导航" })).toBeVisible();
  await expect(page.getByRole("main")).toBeVisible();
});

test("routing modes support arrow keys and preserve a single tab stop", async ({ page }) => {
  await page.goto(base + "/?preview=1#/");
  const modes = page.getByRole("radiogroup", { name: "出站模式" });
  await modes.getByRole("radio", { name: "规则" }).focus();
  await page.keyboard.press("ArrowRight");
  const selected = modes.getByRole("radio", { name: "全局" });
  await expect(selected).toBeChecked();
  await expect(selected).toBeFocused();
  await page.keyboard.press("End");
  await expect(modes.getByRole("radio", { name: "直连" })).toBeChecked();
  await expect(modes.locator('[tabindex="0"]')).toHaveCount(1);
});

test("restoring a session on a protected route skips the sign-in screen", async ({ page }) => {
  let release!: () => void;
  const held = new Promise<void>(resolve => { release = resolve; });
  await page.route("**/src/preview/fixtures.ts*", async route => {
    await held;
    await route.continue();
  });
  await page.goto(base + "/?preview=1#/nodes", { waitUntil: "domcontentloaded" });
  try {
    await expect(page.locator(".bootstrap-veil")).toHaveAttribute("aria-busy", "true");
    await expect(page.locator(".auth-layout")).toHaveCount(0);
  } finally {
    release();
  }
  await expect(page.locator("#main-content")).toBeVisible();
  await expect(page.locator(".bootstrap-veil")).toHaveAttribute("aria-busy", "false");
  await expect(page).toHaveURL(/#\/nodes$/);
});

test("quick navigation filters routes, accepts Enter and restores keyboard focus", async ({ page }) => {
  await page.goto(base + "/?preview=1#/");
  const trigger = page.getByRole("button", { name: "快速跳转" });
  await expect(trigger).toBeVisible();
  await page.keyboard.press("Control+k");
  const dialog = page.getByRole("dialog", { name: "快速跳转" });
  const input = dialog.getByRole("combobox");
  await expect(input).toBeFocused();
  await input.fill("xyzzy");
  await expect(dialog.getByText("没有匹配的页面")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(dialog).toBeHidden();
  await expect(trigger).toBeFocused();

  await page.setViewportSize({ width: 640, height: 360 });
  await trigger.click();
  await expect(dialog).toBeInViewport({ ratio: 1 });
  await expect(input).toHaveValue("");
  await input.fill("节点");
  await expect(dialog.getByRole("option", { name: "节点", exact: true })).toBeVisible();
  await input.press("ArrowDown");
  await input.press("Enter");
  await expect(page).toHaveURL(/#\/nodes$/);
  await expect(dialog).toBeHidden();
  await expect(page.getByRole("main")).toBeFocused();
});

test("new pages start at the top after scrolling a compact view", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 710 });
  await page.goto(base + "/?preview=1#/settings");
  await expect(page.getByRole("main")).toBeVisible();
  await page.evaluate(() => window.scrollTo(0, document.body.scrollHeight));
  await expect.poll(() => page.evaluate(() => window.scrollY)).toBeGreaterThan(100);
  await page.evaluate(() => { window.location.hash = "/nodes"; });
  await expect(page).toHaveURL(/#\/nodes$/);
  await expect.poll(() => page.evaluate(() => window.scrollY)).toBe(0);
});
