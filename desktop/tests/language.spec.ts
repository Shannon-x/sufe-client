import { test, expect, type Page } from "@playwright/test";

const base = process.env.SUFE_TEST_URL || "http://127.0.0.1:1420";

// Supply English operator content so node names, ticket subjects and plan
// descriptions cannot mask untranslated labels owned by the application.
async function useEnglishOperator(page: Page) {
  await page.route("**/src/platform.ts*", (route) => route.fulfill({
    contentType: "application/javascript",
    body: `
      import { previewInvoke } from '/src/preview/fixtures.ts';
      export const isPreview = true, isDesktop = false;
      export async function listen() { return () => {}; }
      export async function invoke(command, args) {
        if (command === 'fetch_ticket') return {id: 1, subject: 'Billing question', status: 0, level: 1, message: []};
        const result = await previewInvoke(command, args);
        switch (command) {
          case 'fetch_plans': return result.map(p => ({...p, name: 'Plan ' + p.id, content: 'Monthly data allowance'}));
          case 'preview_subscribe_nodes': return result.map((n,i) => ({...n, name: 'Tokyo ' + i}));
          case 'fetch_notices': return [{id: 1, title: 'Maintenance schedule', content: 'Welcome!', tags: []}];
          case 'fetch_payment_methods': return result.map(p => ({...p, name: 'Payment option ' + p.id}));
          default: return result;
        }
      }
    `,
  }));
}

async function verifyEnglish(page: Page) {
  const content = await page.evaluate(() => {
    const labels = [...document.querySelectorAll("[aria-label], [placeholder], [title]")].flatMap(el =>
      ["aria-label", "placeholder", "title"].map(name => el.getAttribute(name) || "")
    );
    return [document.body.innerText, ...labels].join("\n").replaceAll("简体中文", "");
  });
  expect(content, page.url()).not.toMatch(/\b(?:ui|workspace|nodeViews)\.\w+/);
  expect(content.match(/[^\n]*\p{Script=Han}[^\n]*/gu) || [], page.url()).toEqual([]);
}

test("English persists and localizes every workspace route, form labels and checkout", async ({ page }) => {
  test.setTimeout(120_000);
  await useEnglishOperator(page);
  await page.goto(base + "/?preview=1#/settings");
  await page.getByRole("combobox", { name: "界面语言", exact: true }).selectOption("en-US");
  await expect(page.locator("html")).toHaveAttribute("lang", "en-US");
  await expect(page.getByRole("heading", { name: "Preferences", exact: true })).toBeVisible();
  await expect(page.getByText("Show / hide window", { exact: true })).toBeVisible();
  await verifyEnglish(page);
  await page.reload();
  await expect(page.getByRole("heading", { name: "Preferences", exact: true })).toBeVisible();
  await expect(page.getByRole("combobox", { name: "Language", exact: true })).toHaveValue("en-US");
  const views = [
    ["/", "Ready to connect"], ["/nodes", "Nodes"], ["/plans", "Plan 1"], ["/orders", "Order history"],
    ["/rules", "Routing rules"], ["/connections", "Connections"], ["/logs", "Runtime logs"],
    ["/notices", "Maintenance schedule"], ["/account", "My account"], ["/support", "How can we help?"],
    ["/tickets", "Support tickets"], ["/tickets/1", "Billing question"],
  ];
  for (const [route, landmark] of views) {
    await page.goto(base + "/?preview=1#" + route);
    await expect(page.locator("#main-content").getByText(landmark, { exact: true }).first()).toBeVisible({ timeout: 20_000 });
    await verifyEnglish(page);
    if (route === "/plans") {
      await page.getByRole("button", { name: /^Choose plan/ }).first().click();
      await expect(page.getByText("Confirm subscription", { exact: true })).toBeVisible();
      await verifyEnglish(page);
      await page.keyboard.press("Escape");
    }
  }
  await page.goto(base + "/?preview=1#/settings");
  await page.getByRole("combobox", { name: "Language", exact: true }).selectOption("zh-CN");
  await expect(page.getByText("显示 / 隐藏主窗口", { exact: true })).toBeVisible();
});

test("new users can choose English before signing in", async ({ page }) => {
  await page.goto(base + "/#/login");
  await page.getByRole("combobox", { name: "界面语言", exact: true }).selectOption("en-US");
  for (const route of ["/login", "/register", "/forget-password"]) {
    await page.goto(base + "/#" + route);
    await expect(page.locator('input[type="password"]').first()).toBeVisible();
    await verifyEnglish(page);
  }
});

test("subscription cards and checkout retain readable colors in dark mode", async ({ page }) => {
  await page.goto(base + "/?preview=1#/plans");
  await page.getByRole("button", { name: "切换深色主题" }).click();
  await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");

  async function contrast(surface: string, copy: string) {
    const ratio = await page.locator(surface).first().evaluate((element, selector) => {
      const background = getComputedStyle(element).backgroundColor;
      const foreground = getComputedStyle(element.querySelector(selector)!).color;
      const luminance = (rgb: string) => {
        const channels = rgb.match(/[\d.]+/g)!.slice(0, 3).map(channel => {
          const value = Number(channel) / 255;
          return value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4;
        });
        return channels[0] * 0.2126 + channels[1] * 0.7152 + channels[2] * 0.0722;
      };
      const bg = luminance(background), fg = luminance(foreground);
      return { bg, ratio: (Math.max(bg, fg) + 0.05) / (Math.min(bg, fg) + 0.05) };
    }, copy);
    expect(ratio.bg).toBeLessThan(0.15);
    expect(ratio.ratio).toBeGreaterThanOrEqual(4.5);
  }

  await contrast(".plan-card", ".plan-description");
  await page.getByRole("button", { name: /选择此套餐/ }).first().click();
  await expect(page.getByText("确认订阅", { exact: true })).toBeVisible();
  await contrast(".summary", "h2");
});
