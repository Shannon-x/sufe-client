import { test, expect } from '@playwright/test';

const base = process.env.SUFE_TEST_URL || 'http://127.0.0.1:1420';
test.use({ viewport: { width: 360, height: 780 } });

test('live log filtering, pause, resume and clear remain usable in a narrow window', async ({ page }) => {
  await page.goto(base + '/?preview=1#/logs');
  await expect(page.getByRole('heading', { name: '等待内核日志' })).toBeVisible();
  const emit = (level: string, message: string) => page.evaluate(payload => {
    window.dispatchEvent(new CustomEvent('connection://log', { detail: { ...payload, at: new Date().toISOString() } }));
  }, { level, message });
  await emit('debug', 'debug entry');
  await emit('error', 'error entry');
  await page.getByLabel('日志级别').selectOption('debug');
  await expect(page.getByText('debug entry', { exact: true })).toBeVisible();
  await expect(page.getByText('error entry', { exact: true })).toHaveCount(0);
  await page.getByRole('button', { name: '暂停' }).click();
  await emit('debug', 'paused entry');
  await page.getByRole('button', { name: '继续' }).click();
  await emit('debug', 'resumed entry');
  await expect(page.getByText('resumed entry')).toBeVisible();
  await expect(page.getByText('paused entry')).toHaveCount(0);
  await page.getByRole('button', { name: '清空' }).click();
  await expect(page.getByRole('heading', { name: '等待内核日志' })).toBeVisible();
  await expect(page.getByRole('button', { name: '清空' })).toBeDisabled();
});

test('disconnected monitor keeps the search field accessible and destructive actions disabled', async ({ page }) => {
  await page.goto(base + '/?preview=1#/connections');
  await expect(page.getByRole('heading', {name: '连接后即可查看活动连接'})).toBeVisible();
  await page.getByRole('searchbox').fill('example.invalid');
  await page.getByRole('button', {name: '清除搜索'}).click();
  await expect(page.getByRole('searchbox')).toHaveValue('');
  await expect(page.getByRole('button', {name: '关闭全部'})).toBeDisabled();
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
});

test('connected monitor filters live rows and closes only the chosen connection', async ({ page }) => {
  await page.route('**/src/platform.ts*', route => route.fulfill({
    contentType: 'application/javascript',
    body: `
      import { previewInvoke } from '/src/preview/fixtures.ts';
      export const isDesktop = false, isPreview = true;
      let rows = ['alpha.example', 'beta.example'].map((host, i) => ({
        id: String(i), host, destination_ip: '127.0.0.1', destination_port: '443',
        process: 'browser', rule: 'Domain', rule_payload: host, chains: ['local'],
        start: new Date().toISOString(), network: 'tcp', upload: 30, download: i * 100
      }));
      export async function invoke(command, args = {}) {
        if (command === 'connections') return rows;
        if (command === 'close_connection') { rows = rows.filter(row => row.id !== args.id); return; }
        return previewInvoke(command, args);
      }
      export async function listen(event, callback) {
        const listener = e => callback({event, id: 0, payload: e.detail});
        window.addEventListener(event, listener);
        return () => window.removeEventListener(event, listener);
      }
    `,
  }));
  await page.goto(base + '/?preview=1#/');
  await page.getByRole('button', { name: '立即连接', exact: true }).click();
  await expect(page.getByRole('button', { name: '断开连接', exact: true })).toBeVisible();
  await page.evaluate(() => { location.hash = '#/connections'; });
  const rows = page.getByRole('table').locator('tbody tr');
  await expect(rows).toHaveCount(2);
  await page.getByRole('searchbox').fill('beta.example');
  await expect(rows).toHaveCount(1);
  await page.getByRole('button', { name: '关闭 beta.example 的连接' }).click();
  await expect(page.getByRole('heading', { name: '没有匹配的连接' })).toBeVisible();
  await page.getByRole('button', { name: '清除搜索' }).click();
  await expect(rows).toHaveCount(1);
  await expect(rows.first()).toContainText('alpha.example');
});
