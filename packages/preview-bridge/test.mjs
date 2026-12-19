import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createEpicCMS, validateSiteBlocks } from './dist/preview-bridge.js';
import { createServer } from 'node:http';
import { execFile } from 'node:child_process';
import { promisify } from 'node:util';
import { fileURLToPath } from 'node:url';

test('registry, exact versions and invalid declarations', () => {
  const site = createEpicCMS({space:'atelier',components:{hero:()=>{},card:()=>{}},versions:{hero:[1,3]}});
  assert.deepEqual(site.siteBlocks,{hero:[1,3],card:[1]});
  assert.equal(site.supports('hero',2),false);
  assert.equal(site.supports('card',1),true);
  assert.equal(site.supports('toString',1),false);
  for (const value of [null, [], {hero:[]}, {'bad key':[1]}, {hero:[0]}, {hero:[1.2]}]) {
    assert.throws(()=>validateSiteBlocks(value));
  }
});

test('check scans nested blocks and paginated drafts without printing the token', async t => {
  const server=createServer((req,res)=>{
    const url=new URL(req.url,'http://localhost');
    let data;
    if (url.pathname.endsWith('/components')) data=[{key:'cards',kind:'nested',latestVersion:1}];
    else if (url.pathname.endsWith('/contents')) data=url.searchParams.has('cursor') ?
      {data:[{id:'one',path:'/services',blockVersions:{cards:[1],card:[2]}}]} : {data:[],nextCursor:'two'};
    else data={slug:'test',locales:['fr-FR'],siteBlocks:{cards:[1],card:[1]}};
    res.end(JSON.stringify(data));
  });
  await new Promise(resolve=>server.listen(0,'127.0.0.1',resolve));
  t.after(()=>server.close());
  const env={EPICCMS_URL:`http://127.0.0.1:${server.address().port}`,EPICCMS_SPACE:'test',EPICCMS_TOKEN:'fixture-no-access'};
  await assert.rejects(promisify(execFile)(process.execPath,[fileURLToPath(new URL('./check.mjs',import.meta.url)),'check'],{env}),err=>{
    assert.equal(err.code,1);
    assert.match(err.stdout,/fr-FR \/services : card v2/);
    assert.ok(!(err.stdout+err.stderr).includes(env.EPICCMS_TOKEN));
    return true;
  });
});

test('types writes the generated module and --check detects an outdated file', async t => {
  const { mkdtemp, readFile, rm } = await import('node:fs/promises');
  const { tmpdir } = await import('node:os');
  const { join } = await import('node:path');
  let module = 'export type EpicNestedBlock = never;\n';
  const server = createServer((req, res) => {
    if (req.headers.authorization !== 'Bearer fixture-no-access') { res.statusCode = 401; return res.end(); }
    res.end(new URL(req.url, 'http://localhost').pathname.endsWith('/typescript') ? module : '{}');
  });
  await new Promise(resolve => server.listen(0, '127.0.0.1', resolve));
  const dir = await mkdtemp(join(tmpdir(), 'epiccms-types-'));
  t.after(async () => { server.close(); await rm(dir, { recursive: true, force: true }); });
  const env = { EPICCMS_URL: `http://127.0.0.1:${server.address().port}`, EPICCMS_SPACE: 'test', EPICCMS_TOKEN: 'fixture-no-access' };
  const cli = fileURLToPath(new URL('./check.mjs', import.meta.url));
  const run = (...args) => promisify(execFile)(process.execPath, [cli, 'types', ...args], { env, cwd: dir });
  const file = join(dir, 'epiccms.ts');
  await run(file);
  assert.equal(await readFile(file, 'utf8'), module);
  assert.match((await run('--check', file)).stdout, /à jour/);
  module += 'export const EPIC_SCHEMA_VERSIONS = {} as const;\n';
  await assert.rejects(run('--check', file), err => err.code === 1 && /pas à jour/.test(err.stdout));
  await run();
  assert.equal(await readFile(join(dir, 'epiccms.ts'), 'utf8'), module);
});
