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
