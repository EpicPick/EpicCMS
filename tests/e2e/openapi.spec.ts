import { expect, test } from '@playwright/test';
import Ajv2020 from 'ajv/dist/2020';
import addFormats from 'ajv-formats';
import { parse } from 'yaml';
import { creds } from './helpers';

test('contrat OpenAPI : création, simulation, sauvegarde et conflits', async ({ request }) => {
  const response = await request.get('/api/v1/openapi.yaml');
  expect(response.status()).toBe(200);
  expect(response.headers()['content-type']).toContain('application/yaml');
  const spec = parse(await response.text());
  const ajv = new Ajv2020({ allErrors: true });
  addFormats(ajv);
  // Resolve local OpenAPI references as JSON Schema references, including nested documents.
  for (const [name, schema] of Object.entries(spec.components.schemas)) {
    ajv.addSchema(schema as object, `#/components/schemas/${name}`);
  }
  const auth = await request.post('/api/v1/auth/login', { data: creds.users.admin });
  expect(auth.status()).toBe(200);
  const csrf = (await auth.json()).csrfToken;
  const contents = '/api/v1/spaces/{space}/contents';
  const revisions = `${contents}/{id}/revisions`;
  let id = '';

  async function post(route: string, data: object, status: number, ifMatch?: string, valid = true) {
    const operation = spec.paths[route].post;
    const schema = operation.requestBody.content['application/json'].schema;
    expect(ajv.validate(schema, data), ajv.errorsText()).toBe(valid);
    const res = await request.post(route.replace('{space}', 'atelier').replace('{id}', id), {
      data, headers: { 'x-csrf-token': csrf, ...(ifMatch && { 'If-Match': ifMatch }) },
    });
    expect(res.status()).toBe(status);
    const definition = operation.responses[status];
    expect(definition).toBeDefined();
    const contract = definition.$ref ? spec.components.responses[definition.$ref.split('/').pop()] : definition;
    const mime = res.headers()['content-type'].split(';')[0];
    const body = await res.json();
    expect(ajv.validate(contract.content[mime].schema, body), ajv.errorsText()).toBe(true);
    if (status < 400) {
      const etag = res.headers().etag;
      const header = spec.components.headers[contract.headers.ETag.$ref.split('/').pop()];
      expect(ajv.validate(header.schema, etag)).toBe(true);
      expect(etag).toBe(`"${body.version}"`);
    } else {
      expect(body.status).toBe(status);
      expect(body.requestId).toBe(res.headers()['x-request-id']);
    }
    return body;
  }

  const page = await post(contents, { type: 'page', name: `Contrat ${Date.now()}` }, 201);
  id = page.id;
  const operations = [{ op: 'set_field', field: 'title', value: 'Titre du contrat' }];
  const dryRun = await post(revisions, { operations, expectedVersion: 1, dryRun: true }, 200);
  expect(dryRun).toMatchObject({ version: 1, changed: true, dryRun: true, revisionId: null });
  const saved = await post(revisions, { document: dryRun.document }, 201, '"1"');
  expect(saved).toMatchObject({ version: 2, changed: true, contentId: id });
  expect(saved.revisionId).toBeTruthy();
  const unchanged = await post(revisions, { operations, expectedVersion: 2 }, 200);
  expect(unchanged).toMatchObject({ version: 2, changed: false, revisionId: null });
  await post(revisions, { operations }, 400);
  await post(revisions, { document: saved.document, operations, expectedVersion: 2 }, 400, undefined, false);
  expect((await post(revisions, { operations, expectedVersion: 1 }, 409)).currentVersion).toBe(2);
  expect((await post(revisions, { operations }, 412, '"1"')).currentVersion).toBe(2);
  const invalid = await post(revisions, { document: { ...saved.document, component: 'article' }, expectedVersion: 2 }, 422);
  expect(invalid.errors[0].path).toBe('/document/component');
});
