import { expect, test } from '@playwright/test';

test('texte riche : liens internes, listes, annulation et lecture seule', async ({ page, browserName }) => {
  await page.goto('/login');
  const contentId = '0193981a-58d5-7813-a648-221000000001';
  await page.evaluate(async contentId => {
    await customElements.whenDefined('epic-richtext');
    for (const readonly of [true, false]) {
      const field = document.createElement('epic-richtext');
      field.dataset.readonly = String(readonly);
      field.dataset.label = readonly ? 'Lecture seule' : 'Texte riche';
      field.dataset.initial = JSON.stringify({ type: 'doc', content: [
        { type: 'paragraph', content: [
          { type: 'link', contentId, content: [{ type: 'text', text: 'Article' }] },
          { type: 'text', text: ' à lire' },
        ] },
      ] });
      document.body.prepend(field);
    }
  }, contentId);
  const readonly = page.getByRole('textbox', { name: 'Lecture seule' });
  await expect(readonly).toHaveAttribute('contenteditable', 'false');
  const field = page.locator('epic-richtext[data-readonly=false]');
  const editor = field.getByRole('textbox');
  await editor.click();
  await page.keyboard.press('End');
  await field.getByRole('button', { name: 'Liste à puces' }).click();
  await expect(editor.locator('ul li')).toHaveText('Article à lire');
  const value = await field.evaluate(el => JSON.parse((el as HTMLInputElement).value));
  expect(value.content[0].content[0].content[0]).toEqual({
    type: 'link', contentId, content: [{ type: 'text', text: 'Article' }],
  });
  await page.keyboard.press('Control+z');
  await expect(editor.locator('ul')).toHaveCount(0);
  await field.getByRole('combobox').selectOption('h2');
  await expect(editor.locator('h2')).toHaveText('Article à lire');
  await page.keyboard.press('Control+a');
  page.once('dialog', dialog => dialog.accept('https://example.org/'));
  await field.getByRole('button', { name: 'Lien' }).click();
  const updated = await field.evaluate(el => JSON.parse((el as HTMLInputElement).value));
  expect(updated.content[0].content[0].href).toBe('https://example.org/');
  const html = '<p><a href="javascript:alert(1)">Texte collé</a><img src="x" onerror="alert(1)"></p>';
  if (browserName === 'firefox') {
    // scripted paste events carry no data in Firefox: a real copy and paste
    await page.evaluate((html) => document.addEventListener('copy', (e) => {
      e.clipboardData!.setData('text/html', html);
      e.preventDefault();
      e.stopImmediatePropagation();
    }, { capture: true, once: true }), html);
    await editor.press('Control+a');
    await page.keyboard.press('Control+c');
    await page.keyboard.press('Control+v');
  } else {
    await editor.evaluate((el, html) => {
      const data = new DataTransfer();
      data.setData('text/html', html);
      el.dispatchEvent(new ClipboardEvent('paste', { clipboardData: data, bubbles: true, cancelable: true }));
    }, html);
  }
  await expect(editor).toContainText('Texte collé');
  await expect(editor.locator('img, a, .rt-link')).toHaveCount(0);
  expect(await field.evaluate(el => (el as HTMLInputElement).value)).not.toContain('javascript:');
});
