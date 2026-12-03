import { expect, test, type Locator, type Page } from "@playwright/test";

const base = process.env.SUFE_TEST_URL || "http://127.0.0.1:1420";

async function openQuickJump(page: Page) {
  await page.goto(base + "/?preview=1#/");
  const trigger = page.getByRole("button", { name: "快速跳转" });
  await trigger.focus();
  await page.keyboard.press("Control+k");
  const dialog = page.getByRole("dialog", { name: "快速跳转" });
  await expect(dialog.getByRole("combobox")).toBeFocused();
  return { trigger, dialog, surfaces: [
    page.locator(".workspace-header"), page.locator(".connection-bar"),
    page.locator(".map-controls"), dialog,
  ] };
}

async function paint(surface: Locator) {
  return surface.evaluate((element) => {
    const style = getComputedStyle(element);
    const canvas = document.createElement("canvas");
    canvas.width = canvas.height = 1;
    const ctx = canvas.getContext("2d")!;
    function layer(color: string) {
      ctx.fillStyle = color;
      ctx.fillRect(0, 0, 1, 1);
      return ctx.getImageData(0, 0, 1, 1).data;
    }
    function luminance(pixel: Uint8ClampedArray) {
      const [r, g, b] = Array.from(pixel).map((value) => {
        const channel = value / 255;
        return channel <= 0.04045 ? channel / 12.92 : ((channel + 0.055) / 1.055) ** 2.4;
      });
      return 0.2126 * r + 0.7152 * g + 0.0722 * b;
    }

    const alpha = layer(style.backgroundColor)[3];
    // Blend the panel fill over the workspace before assessing text contrast.
    layer(getComputedStyle(document.documentElement).getPropertyValue("--bg"));
    const bg = luminance(layer(style.backgroundColor));
    const fg = luminance(layer(getComputedStyle(element.querySelector("input") ?? element).color));
    return {
      alpha,
      filter: style.backdropFilter,
      contrast: (Math.max(bg, fg) + 0.05) / (Math.min(bg, fg) + 0.05),
    };
  });
}

test("dark overview and quick jump use readable frosted surfaces", async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem("xboard.theme", "dark"));
  const { surfaces, dialog, trigger } = await openQuickJump(page);
  await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
  for (const surface of surfaces) {
    const { alpha, filter, contrast } = await paint(surface);
    expect(filter).toMatch(/blur\([1-9][\d.]*px\)/);
    expect(alpha).toBeGreaterThan(0);
    expect(alpha).toBeLessThan(255);
    expect(contrast).toBeGreaterThanOrEqual(4.5);
  }
  await page.keyboard.press("Escape");
  await expect(dialog).toBeHidden();
  await expect(trigger).toBeFocused();
});

for (const [name, value] of [["prefers-reduced-transparency", "reduce"], ["forced-colors", "active"]]) {
  test(`${name} switches the open dialog and overview controls to solid surfaces`, async ({ page }) => {
    const { surfaces, dialog } = await openQuickJump(page);
    const cdp = await page.context().newCDPSession(page);
    await cdp.send("Emulation.setEmulatedMedia", { features: [{ name, value }] });
    expect(await page.evaluate((query) => matchMedia(query).matches, `(${name}: ${value})`)).toBe(true);
    for (const surface of surfaces) {
      await expect.poll(() => paint(surface)).toMatchObject({ alpha: 255, filter: "none" });
    }
    const input = dialog.getByRole("combobox");
    await input.fill("节点");
    await expect(dialog.getByRole("option", { name: "节点", exact: true })).toBeVisible();
    await input.press("ArrowDown");
    await input.press("Enter");
    await expect(page).toHaveURL(/#\/nodes$/);
    await expect(page.getByRole("main")).toBeFocused();
  });
}

function highlight(surface: Locator) {
  return surface.evaluate((element) => {
    const { style } = element as HTMLElement;
    return ["--liquid-x", "--liquid-y"].map(key => style.getPropertyValue(key));
  });
}

async function pointAt(page: Page, header: Locator, x: number, y: number) {
  const box = await header.boundingBox();
  if (!box) throw new Error("Workspace header is not visible");
  await page.mouse.move(box.x + box.width * x / 100, box.y + box.height * y / 100);
}

async function expectHighlight(header: Locator, x: number, y: number) {
  await expect.poll(async () => {
    const [actualX, actualY] = (await highlight(header)).map(parseFloat);
    return Math.max(Math.abs(actualX - x), Math.abs(actualY - y));
  }).toBeLessThan(2);
}

async function deformation(button: Locator) {
  return button.evaluate(async element => {
    // Flush the pressed state and wait for the button's own transition.
    getComputedStyle(element).transform;
    await Promise.all(element.getAnimations().map(animation => animation.finished));
    const { transform, scale, translate } = getComputedStyle(element);
    const unchanged = transform === "none" || new DOMMatrixReadOnly(transform).isIdentity;
    return [unchanged ? "none" : transform, scale, translate];
  });
}

test("pointer light follows the cursor across the material and resets on exit", async ({ page }) => {
  await page.goto(base + "/?preview=1#/");
  const header = page.locator(".workspace-header");
  await expect(header).toBeVisible();
  await pointAt(page, header, 22, 28);
  await expectHighlight(header, 22, 28);
  const first = await header.evaluate(el => getComputedStyle(el).backgroundImage);
  await pointAt(page, header, 58, 70);
  await expectHighlight(header, 58, 70);
  await expect.poll(() => header.evaluate(el => getComputedStyle(el).backgroundImage)).not.toBe(first);
  await page.getByRole("main").getByRole("heading", { level: 1 }).hover();
  await expect.poll(() => highlight(header)).toEqual(["", ""]);

  const connect = page.getByRole("button", { name: "立即连接", exact: true });
  await connect.hover();
  const resting = await deformation(connect);
  await page.mouse.down();
  expect(await connect.evaluate(el => el.matches(":active"))).toBe(true);
  expect(await deformation(connect)).not.toEqual(resting);
  await page.mouse.up();
  await expect(page.getByRole("button", { name: "断开连接", exact: true })).toBeVisible();
  await expect.poll(() => deformation(page.locator(".power-button"))).toEqual(resting);
});

for (const feature of ["prefers-reduced-motion", "prefers-reduced-transparency"]) {
  test(`${feature} clears pointer light and suppresses press deformation`, async ({ page }) => {
    await page.goto(base + "/?preview=1#/");
    const header = page.locator(".workspace-header");
    await expect(header).toBeVisible();
    await pointAt(page, header, 24, 35);
    await expectHighlight(header, 24, 35);
    const cdp = await page.context().newCDPSession(page);
    await cdp.send("Emulation.setEmulatedMedia", { features: [{ name: feature, value: "reduce" }] });
    await expect.poll(() => highlight(header)).toEqual(["", ""]);
    await pointAt(page, header, 52, 68);
    // The highlight uses requestAnimationFrame. Read after its paint opportunity.
    await header.evaluate(() => new Promise<void>(resolve => requestAnimationFrame(() => requestAnimationFrame(() => resolve()))));
    expect(await highlight(header)).toEqual(["", ""]);
    const connect = page.getByRole("button", { name: "立即连接", exact: true });
    await connect.hover();
    const resting = await deformation(connect);
    await page.mouse.down();
    expect(await connect.evaluate(el => el.matches(":active"))).toBe(true);
    expect(await deformation(connect)).toEqual(resting);
    await page.mouse.up();
    await expect(page.getByRole("button", { name: "断开连接", exact: true })).toBeVisible();

    const lens = page.locator(".outbound-lens-track");
    const timings = await lens.evaluate(el => getComputedStyle(el, "::before").transitionDuration);
    expect(timings.split(",").every(duration => parseFloat(duration) === 0)).toBe(true);
  });
}

test.describe("compact touch controls", () => {
  test.use({ viewport: { width: 360, height: 740 }, hasTouch: true, isMobile: true });

  test("map overlays accept taps, align the selected lens, and leave no pointer highlight", async ({ page }) => {
    await page.goto(base + "/?preview=1#/");
    const global = page.getByRole("radio", { name: "全局", exact: true });
    await global.tap();
    await expect(global).toHaveAttribute("aria-checked", "true");
    await expect.poll(() => global.evaluate(button => {
      const track = button.parentElement!.querySelector(".outbound-lens-track")!;
      const lens = getComputedStyle(track, "::before");
      const selected = button.getBoundingClientRect();
      const lensLeft = track.getBoundingClientRect().left + parseFloat(lens.left);
      return Math.max(Math.abs(lensLeft - selected.left), Math.abs(parseFloat(lens.width) - selected.width));
    })).toBeLessThan(2);

    await page.getByRole("button", { name: "立即连接", exact: true }).tap();
    await page.getByRole("button", { name: "断开连接", exact: true }).tap();
    await expect(page.getByRole("button", { name: "立即连接", exact: true })).toBeVisible();
    expect(await highlight(page.locator(".map-controls"))).toEqual(["", ""]);
    await page.locator(".selected-node").tap();
    await expect(page).toHaveURL(/#\/nodes$/);
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(360);
  });
});

test("login glass bends visible contours at the rim without displacing the form", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 850 });
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto(base + "/#/login");
  const card = page.locator(".auth-card-layout");
  const lens = card.locator(".glass-refraction");
  await expect(card.locator('input[type="password"]')).toBeVisible();
  await lens.locator("[filter]").waitFor({ state: "attached" });
  await page.evaluate(() => document.fonts.ready.then(() => undefined));

  await expect(page.locator(".bootstrap-veil")).toHaveAttribute("aria-busy", "false");
  await expect(page.locator(".bootstrap-veil .n-spin-body")).toBeHidden();
  // Font readiness and SVG attachment precede the compositor's final painted frame.
  // Compare settled frames on both sides of the optical control.
  async function captureStable() {
    const capture = () => card.screenshot({ scale: "css", caret: "hide", animations: "disabled" });
    let previous = await capture();
    await expect.poll(async () => {
      const current = await capture();
      const settled = current.equals(previous);
      previous = current;
      return settled;
    }, { message: "wait for consecutive identical login-card frames" }).toBe(true);
    return previous.toString("base64");
  }
  const refracted = await captureStable();
  // Change only SVG sampling displacement; the background, sheen, shadow
  // and form stay in the same positions for the optical control.
  await lens.locator("feDisplacementMap").evaluate(filter => filter.setAttribute("scale", "0"));
  await page.evaluate(() => new Promise<void>(resolve => requestAnimationFrame(() => requestAnimationFrame(() => resolve()))));
  const neutral = await captureStable();

  const delta = await page.evaluate(async (captures) => {
    const images = await Promise.all(captures.map(async png => {
      const image = new Image();
      image.src = "data:image/png;base64," + png;
      await image.decode();
      return image;
    }));
    const [{ naturalWidth: width, naturalHeight: height }, reference] = images;
    if (width !== reference.naturalWidth || height !== reference.naturalHeight)
      throw new Error("The form changed size between captures");

    const canvas = document.createElement("canvas");
    canvas.width = width;
    canvas.height = height;
    const ctx = canvas.getContext("2d", { willReadFrequently: true })!;
    const [on, off] = images.map(image => {
      ctx.drawImage(image, 0, 0);
      return ctx.getImageData(0, 0, width, height).data;
    });
    let rim = 0, interior = 0;
    const changedBounds = { left: width, top: height, right: -1, bottom: -1 };
    for (let y = 0; y < height; y++) {
      for (let x = 0; x < width; x++) {
        const i = (y * width + x) * 4;
        if (Math.max(Math.abs(on[i] - off[i]), Math.abs(on[i + 1] - off[i + 1]),
            Math.abs(on[i + 2] - off[i + 2])) < 4) continue;
        const depth = Math.min(x, y, width - 1 - x, height - 1 - y);
        if (depth < 12) rim++;
        if (depth >= 24) {
          interior++;
          changedBounds.left = Math.min(changedBounds.left, x);
          changedBounds.top = Math.min(changedBounds.top, y);
          changedBounds.right = Math.max(changedBounds.right, x);
          changedBounds.bottom = Math.max(changedBounds.bottom, y);
        }
      }
    }
    return { rim, interior, changedBounds };
  }, [refracted, neutral]);
  expect(delta.rim, "visible contour pixels displaced along the edge").toBeGreaterThan(30);
  expect(delta.interior, `changed pixels inside the form at ${JSON.stringify(delta.changedBounds)}`).toBe(0);
});
