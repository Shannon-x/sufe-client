import { expect, test } from "@playwright/test";

const base = process.env.SUFE_TEST_URL || "http://127.0.0.1:1420";

test("offline latency measures the filtered list without connecting", async ({
  page,
}) => {
  await page.goto(base + "/?preview=1#/nodes");
  await page.getByRole("searchbox", { name: "搜索线路或协议" }).fill("东京");
  await page.getByRole("button", { name: "一键测速" }).click();
  await expect(page.locator(".node-card .delay")).toHaveText("52 ms");
  await page.getByRole("searchbox").fill("");
  await expect(page.locator(".untested")).toHaveCount(7);
  await page.getByRole("button", { name: "策略组", exact: true }).click();
  await expect(page.getByRole("heading", { name: "Backup" })).toBeVisible();
  await expect(page.locator(".policy-group select")).toHaveCount(0);
  await page.locator(".policy-group").last().locator("summary").click();
  await expect(
    page.locator(".policy-group").last().getByText("日本 · 东京 01"),
  ).toBeVisible();
});

test("policy groups select independently and automatic groups can release a pin", async ({
  page,
}) => {
  await page.goto(base + "/?preview=1#/");
  await page.getByRole("button", { name: "立即连接", exact: true }).click();
  await expect(
    page.getByRole("button", { name: "断开连接", exact: true }),
  ).toBeVisible();
  await page.getByRole("link", { name: "节点", exact: true }).click();
  await page.getByRole("button", { name: "策略组", exact: true }).click();

  const primary = page.getByLabel("选择 选择节点 的成员");
  const media = page.getByLabel("选择 Media 的成员");
  const auto = page.getByLabel("选择 Auto 的成员");
  await expect(page.getByLabel("选择 Backup 的成员")).toBeVisible();
  await expect(primary).toHaveValue("香港 · 优选 01");
  await media.selectOption("日本 · 东京 01");
  await expect(media).toHaveValue("日本 · 东京 01");
  await expect(primary).toHaveValue("香港 · 优选 01");

  await auto.selectOption("美国 · 洛杉矶 01");
  await expect(auto.locator("..").locator("strong")).toHaveText(
    "美国 · 洛杉矶 01",
  );
  await auto.selectOption("");
  await expect(auto.locator("..").locator("strong")).toHaveText(
    "香港 · 优选 01",
  );
  await expect(media).toHaveValue("日本 · 东京 01");
});

test("an offline selection takes effect on the next connection", async ({
  page,
}) => {
  await page.goto(base + "/?preview=1#/nodes");
  await page
    .locator(".node-main")
    .filter({ hasText: "日本 · 东京 01" })
    .click();
  await page.getByRole("link", { name: "总览", exact: true }).click();
  await page.getByRole("button", { name: "立即连接", exact: true }).click();
  await expect(
    page.getByRole("button", { name: "断开连接", exact: true }),
  ).toBeVisible();
  await page.getByRole("link", { name: "节点", exact: true }).click();
  await page.getByRole("button", { name: "策略组", exact: true }).click();
  await expect(page.getByLabel("选择 选择节点 的成员")).toHaveValue(
    "日本 · 东京 01",
  );
});
