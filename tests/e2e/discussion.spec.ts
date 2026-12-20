import { test, expect } from '@playwright/test';
import { login, waitSaved, creds } from './helpers';

test('Discussion : attribution, correction et notification personnelle', async ({page, browser}) => {
  await login(page);
  const { csrfToken } = await (await page.request.get('/api/v1/auth/session')).json();
  const path = `/discussion-${Date.now()}`;
  const { id } = await (await page.request.post('/api/v1/spaces/atelier/contents', {
    headers: {'x-csrf-token': csrfToken}, data: {type:'page', path, name:'Discussion'},
  })).json();
  const members = await (await page.request.get('/api/v1/spaces/atelier/members')).json();
  const editor = members.find((m: {email: string}) => m.email === creds.users.editor.email);
  await page.goto(`/s/atelier/edit/${id}`);
  await waitSaved(page);
  await page.getByRole('button',{name:'Discussion'}).click();
  const modal = page.getByRole('dialog',{name:'Discussion'});
  await modal.getByLabel('Destinataire').selectOption(editor.userId);
  await modal.getByText('Attribuer',{exact:true}).click();
  await expect(modal.getByText(`Responsable : ${editor.displayName}`)).toBeVisible();
  await modal.getByLabel('Message').fill('Revoir le titre');
  await modal.getByText('Demander une correction').click();
  await expect(modal.getByText('Revoir le titre')).toBeVisible();
  const other = await browser.newPage();
  await login(other,'editor');
  const notice = other.getByRole('listitem').filter({hasText:path}).filter({hasText:'Correction demandée'});
  await notice.getByText('Marquer comme lu').click();
  await expect(notice).toHaveCount(0);
  await other.close();
  await modal.getByText('Marquer comme corrigé').click();
  await expect(modal.getByText('Correction terminée',{exact:false})).toBeVisible();
});
