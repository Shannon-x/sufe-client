import { test, expect, type Page } from '@playwright/test';
test.use({ viewport: { width: 1440, height: 1000 } });
const base = process.env.SUFE_TEST_URL || 'http://127.0.0.1:1420';

// Same idea as lifecycle.spec.ts: the native bridge is replaced by a recorder
// that answers from the preview fixtures, optionally with a canned reply or
// a canned failure.
// `desktop` makes the page believe it runs inside the desktop shell so the
// tray synchronisation is exercised too.
async function setup(page: Page, desktop = false) {
  await page.addInitScript(() => {
    const w = window as any;
    w.__calls = [];
    w.__replies = {};
    w.__throws = {};
    w.__emit = (name: string, detail: unknown) => window.dispatchEvent(new CustomEvent(name, { detail }));
  });
  await page.route('**/src/platform.ts*', route => route.fulfill({
    contentType: 'application/javascript',
    body: `
      import { previewInvoke } from '/src/preview/fixtures.ts';
      export const isDesktop = ${desktop}, isPreview = true;
      export async function invoke(command, args = {}) {
        window.__calls.push({command, args});
        if (command in window.__throws) throw window.__throws[command];
        const result = await previewInvoke(command, args);
        return command in window.__replies ? window.__replies[command] : result;
      }
      export async function listen(event, callback) {
        const handler = e => callback({event, id:0, payload:e.detail});
        window.addEventListener(event, handler);
        return () => window.removeEventListener(event, handler);
      }
    `,
  }));
}
// The updater and process plugins talk to the native side directly, so the
// startup check gets its own stand-ins: `__update` is what the update server
// would offer (nothing by default).
async function fakeUpdater(page: Page) {
  await page.route('**/@tauri-apps_plugin-updater.js*', route => route.fulfill({
    contentType: 'application/javascript',
    body: `export async function check() { window.__calls.push({command: 'updater_check', args: {}}); return window.__update ?? null; }`,
  }));
  await page.route('**/@tauri-apps_plugin-process.js*', route => route.fulfill({
    contentType: 'application/javascript',
    body: `export async function relaunch() { window.__calls.push({command: 'relaunch', args: {}}); }`,
  }));
}
async function goto(page: Page, path: string) {
  await page.goto(`${base}/?preview=1#${path}`);
  await expect(page.locator('.app-layout')).toBeVisible();
}
const calls = (page: Page, command: string) =>
  page.evaluate(command => (window as any).__calls.filter((c: any) => c.command === command).map((c: any) => c.args), command);
const commands = (page: Page) => page.evaluate(() => (window as any).__calls.map((c: any) => c.command as string));
const lastTray = async (page: Page) => (await calls(page, 'update_tray')).at(-1)?.snapshot;
const mode = (page: Page, name: string) => page.getByRole('radio', { name, exact: true });

test('outbound mode is remembered before connecting and switched in place once connected', async ({ page }) => {
  await setup(page);
  await goto(page, '/');
  await expect(mode(page, '规则')).toHaveAttribute('aria-checked', 'true');
  await mode(page, '全局').click();
  await expect(page.getByText('已选择全局模式，将在连接时生效')).toBeVisible();
  await expect(mode(page, '全局')).toHaveAttribute('aria-checked', 'true');
  expect((await calls(page, 'set_outbound_mode')).at(-1)).toEqual({ mode: 'global' });

  // A restart must hand the saved choice back to the native side before any connect.
  await page.reload();
  await expect(page.locator('.app-layout')).toBeVisible();
  await expect(mode(page, '全局')).toHaveAttribute('aria-checked', 'true');
  await expect.poll(() => calls(page, 'set_outbound_mode')).toEqual([{ mode: 'global' }]);

  await page.getByRole('button', { name: '立即连接', exact: true }).click();
  await expect(page.getByRole('button', { name: '断开连接', exact: true })).toBeVisible();
  await mode(page, '直连').click();
  await expect(page.getByText('已切换为直连模式', { exact: true })).toBeVisible();
  await expect(mode(page, '直连')).toHaveAttribute('aria-checked', 'true');
  // Switching in place must not drop the connection.
  expect(await calls(page, 'disconnect')).toHaveLength(0);
  await expect(page.getByRole('heading', { name: '连接已建立', exact: true })).toBeVisible();
});

test('a kernel that cannot switch in place is reconnected, and a refused switch changes nothing', async ({ page }) => {
  await setup(page);
  await goto(page, '/');
  await page.getByRole('button', { name: '立即连接', exact: true }).click();
  await expect(page.getByRole('button', { name: '断开连接', exact: true })).toBeVisible();
  await page.evaluate(() => { (window as any).__replies.set_outbound_mode = 'needs_reconnect'; (window as any).__calls.length = 0; });
  await mode(page, '全局').click();
  await expect(page.getByText('已切换为全局模式，并重新建立了连接')).toBeVisible();
  const sequence = (await commands(page)).filter(c => ['set_outbound_mode', 'disconnect', 'connect'].includes(c));
  expect(sequence).toEqual(['set_outbound_mode', 'disconnect', 'connect']);
  await expect(page.getByRole('heading', { name: '连接已建立', exact: true })).toBeVisible();
  await expect(mode(page, '全局')).toHaveAttribute('aria-checked', 'true');

  // The native side refusing (for example while another operation holds the
  // connection) must leave the previous choice selected.
  await page.evaluate(() => {
    const w = window as any;
    delete w.__replies.set_outbound_mode;
    w.__throws.set_outbound_mode = { kind: 'connection_busy', message: '连接状态正在更新，请稍后重试' };
  });
  await mode(page, '规则').click();
  await expect(page.getByText('连接状态正在更新，请稍后重试')).toBeVisible();
  await expect(mode(page, '全局')).toHaveAttribute('aria-checked', 'true');
  expect(await page.evaluate(() => localStorage.getItem('sufe.outboundMode'))).toBe('global');
});

test('tray menu mirrors the app and tray actions go through the same store', async ({ page }) => {
  const failures: string[] = [];
  page.on('pageerror', e => failures.push(e.message));
  await setup(page, true);
  await goto(page, '/');
  await expect.poll(() => lastTray(page)).toMatchObject({ signed_in: true, connected: false, busy: false, outbound_mode: 'rule', nodes: [], current: null });

  await page.evaluate(() => (window as any).__emit('tray://connect', {}));
  await expect.poll(() => lastTray(page)).toMatchObject({ connected: true, busy: false, group: '选择节点', current: '香港 · 优选 01' });
  expect((await lastTray(page)).nodes).toHaveLength(8);

  await page.evaluate(() => (window as any).__emit('tray://set-outbound', 'global'));
  await expect.poll(() => lastTray(page)).toMatchObject({ outbound_mode: 'global', connected: true });
  await expect(mode(page, '全局')).toHaveAttribute('aria-checked', 'true');

  await page.evaluate(() => (window as any).__emit('tray://select-node', { group: '选择节点', name: '日本 · 东京 01' }));
  await expect.poll(() => lastTray(page)).toMatchObject({ current: '日本 · 东京 01' });
  expect((await calls(page, 'select_proxy')).at(-1)).toEqual({ group: '选择节点', name: '日本 · 东京 01' });
  await expect(page.locator('.selected-node')).toContainText('日本 · 东京 01');

  // The global shortcut toggles; a manual stop must also pause auto-connect.
  await page.evaluate(() => (window as any).__emit('tray://toggle-connection', {}));
  await expect.poll(() => lastTray(page)).toMatchObject({ connected: false, nodes: [] });
  expect(await page.evaluate(() => localStorage.getItem('xboard.manualDisconnect'))).toBe('1');
  await page.evaluate(() => (window as any).__emit('tray://toggle-connection', {}));
  await expect.poll(() => lastTray(page)).toMatchObject({ connected: true });
  expect(await page.evaluate(() => localStorage.getItem('xboard.manualDisconnect'))).toBeNull();

  await page.evaluate(() => (window as any).__emit('tray://open-nodes', {}));
  await expect(page).toHaveURL(/#\/nodes$/);
  expect(failures).toEqual([]);
});

test('settings: start at login, quiet start and shortcut recording', async ({ page }) => {
  await setup(page);
  await goto(page, '/settings');
  const autostart = page.getByRole('switch', { name: '开机自启' });
  const quiet = page.getByRole('switch', { name: '静默启动' });
  await expect(autostart).toHaveAttribute('aria-checked', 'false');
  // Quiet start only means something for a login-time launch.
  await expect(quiet).toBeDisabled();
  await autostart.click();
  await expect(autostart).toHaveAttribute('aria-checked', 'true');
  expect(await calls(page, 'set_autostart')).toEqual([{ enabled: true }]);
  await expect(quiet).toBeEnabled();
  await quiet.click();
  await expect(quiet).toHaveAttribute('aria-checked', 'true');
  expect(await calls(page, 'set_silent_start')).toEqual([{ enabled: true }]);

  const connectKey = page.getByRole('button', { name: '连接 / 断开 快捷键', exact: true });
  const windowKey = page.getByRole('button', { name: '显示 / 隐藏主窗口 快捷键', exact: true });
  await expect(connectKey).toHaveText('点击设置');
  await connectKey.click();
  await expect(connectKey).toHaveText('请按下组合键…');
  await page.keyboard.press('s');
  await expect(page.getByText('快捷键需要包含 Ctrl、Alt 或 Cmd/Win 键').first()).toBeVisible();
  expect(await calls(page, 'set_hotkey')).toHaveLength(0);
  await page.keyboard.press('Control+Alt+s');
  await expect(connectKey).toHaveText('Ctrl + Alt + S');
  expect(await calls(page, 'set_hotkey')).toEqual([{ action: 'toggle_connection', accelerator: 'Control+Alt+KeyS' }]);

  await windowKey.click();
  await expect(windowKey).toHaveText('请按下组合键…');
  await page.keyboard.press('Escape');
  await expect(windowKey).toHaveText('点击设置');
  expect(await calls(page, 'set_hotkey')).toHaveLength(1);

  await page.getByRole('button', { name: '清除 连接 / 断开 快捷键', exact: true }).click();
  await expect(connectKey).toHaveText('点击设置');
  expect((await calls(page, 'set_hotkey')).at(-1)).toEqual({ action: 'toggle_connection', accelerator: null });

  await page.getByLabel('订阅自动更新').selectOption('360');
  const autoUpdate = page.getByRole('switch', { name: '启动时自动检查更新' });
  await expect(autoUpdate).toHaveAttribute('aria-checked', 'true');
  await autoUpdate.click();
  await page.reload();
  await expect(page.locator('.app-layout')).toBeVisible();
  await expect(page.getByLabel('订阅自动更新')).toHaveValue('360');
  await expect(page.getByRole('switch', { name: '启动时自动检查更新' })).toHaveAttribute('aria-checked', 'false');
});

test('background subscription refresh never interrupts a connection and offers a reconnect only when lines changed', async ({ page }) => {
  await page.clock.install();
  await setup(page);
  await goto(page, '/');
  await page.getByRole('button', { name: '立即连接', exact: true }).click();
  await expect(page.getByRole('button', { name: '断开连接', exact: true })).toBeVisible();
  const notice = page.getByText('订阅的线路列表有更新，重新连接后即可使用最新线路。');
  const fetches = async () => (await calls(page, 'preview_subscribe_nodes')).length;
  const before = await fetches();

  // Default interval is one hour; an unchanged list refreshes silently.
  await page.clock.fastForward('01:00:05');
  await expect.poll(fetches).toBe(before + 1);
  await expect(notice).toHaveCount(0);
  expect(await calls(page, 'disconnect')).toHaveLength(0);

  await page.evaluate(() => sessionStorage.setItem('sufe.preview.addedNode', '韩国 · 首尔 01'));
  await page.clock.fastForward('01:00:00');
  await expect(notice).toBeVisible();
  expect(await calls(page, 'disconnect')).toHaveLength(0);
  await expect(page.getByRole('heading', { name: '连接已建立', exact: true })).toBeVisible();

  await page.getByRole('button', { name: '立即重新连接', exact: true }).click();
  await expect(notice).toHaveCount(0);
  await expect(page.getByRole('heading', { name: '连接已建立', exact: true })).toBeVisible();
  expect(await calls(page, 'disconnect')).toHaveLength(1);
});

test('the startup update check stays quiet when up to date, runs once per session and can be turned off', async ({ page }) => {
  await page.clock.install();
  await setup(page, true);
  await fakeUpdater(page);
  await goto(page, '/');
  await page.clock.fastForward('00:09');
  await expect.poll(() => calls(page, 'updater_check')).toHaveLength(1);
  await expect(page.getByText('当前已经是最新版本')).toHaveCount(0);
  await expect(page.getByRole('dialog')).toHaveCount(0);

  // Coming back to the window later in the same session does not ask again.
  await page.reload();
  await expect(page.locator('.app-layout')).toBeVisible();
  await page.clock.fastForward('00:10');
  expect(await calls(page, 'updater_check')).toHaveLength(0);

  // A last-minute opt-out must cancel the already scheduled startup check.
  await page.evaluate(() => sessionStorage.removeItem('sufe.updateChecked'));
  await page.goto(base + '/?preview=1#/settings');
  await page.reload();
  await page.getByRole('switch', { name: '启动时自动检查更新' }).click();
  await page.clock.fastForward('00:10');
  expect(await calls(page, 'updater_check')).toHaveLength(0);

  await page.evaluate(() => {
    sessionStorage.removeItem('sufe.updateChecked');
    localStorage.setItem('sufe.autoCheckUpdate', '0');
  });
  await page.reload();
  await expect(page.locator('.app-layout')).toBeVisible();
  await page.clock.fastForward('00:10');
  expect(await calls(page, 'updater_check')).toHaveLength(0);
});

test('an update found at startup is offered, and installing it drops the connection first', async ({ page }) => {
  await page.clock.install();
  await setup(page, true);
  await fakeUpdater(page);
  await page.addInitScript(() => {
    const w = window as any;
    w.__update = {
      version: '9.9.9',
      body: '',
      downloadAndInstall: async () => { w.__calls.push({ command: 'update_install', args: {} }); },
    };
  });
  await goto(page, '/');
  await page.getByRole('button', { name: '立即连接', exact: true }).click();
  await expect(page.getByRole('button', { name: '断开连接', exact: true })).toBeVisible();
  await page.clock.fastForward('00:09');
  await expect(page.getByText('发现新版本 9.9.9')).toBeVisible();
  await expect(page.getByText('安装更新后将重新启动客户端。')).toBeVisible();
  // Nothing is installed until the user agrees.
  expect(await calls(page, 'update_install')).toHaveLength(0);
  expect(await calls(page, 'disconnect')).toHaveLength(0);

  await page.getByRole('button', { name: '安装并重启', exact: true }).click();
  await expect.poll(async () => (await commands(page)).filter(c => ['disconnect', 'update_install', 'relaunch'].includes(c)))
    .toEqual(['disconnect', 'update_install', 'relaunch']);
});

test('the window is compact for the sign-in screens and roomy for the workspace', async ({ page }) => {
  const layouts = async () => (await calls(page, 'set_window_layout')).map(args => args.layout);
  await setup(page, true);
  await goto(page, '/');
  await expect.poll(layouts).toEqual(['workspace']);
  // Moving around the workspace is not a reason to touch the window.
  await page.getByRole('navigation', { name: '主导航' }).getByRole('link', { name: '节点', exact: true }).click();
  await expect(page).toHaveURL(/#\/nodes$/);

  await page.getByRole('button', { name: '退出登录' }).click();
  await page.getByRole('dialog').getByRole('button', { name: '退出登录' }).click();
  await expect(page.locator('.auth-layout')).toBeVisible();
  await expect.poll(layouts).toEqual(['workspace', 'sign_in']);
  // Neither is moving between the sign-in screens.
  await page.getByRole('button', { name: '注册账号' }).click();
  await expect(page).toHaveURL(/#\/register$/);
  expect(await layouts()).toEqual(['workspace', 'sign_in']);
});

test('opening a workspace address while signed out only ever asks for the compact window', async ({ page }) => {
  await setup(page, true);
  await page.addInitScript(() => { (window as any).__replies.hydrate_session = null; });
  await page.goto(`${base}/?preview=1#/nodes`);
  await expect(page.locator('.auth-layout')).toBeVisible();
  await expect.poll(async () => (await calls(page, 'set_window_layout')).map(args => args.layout)).toEqual(['sign_in']);
});
