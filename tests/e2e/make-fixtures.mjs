// Generates original demo artwork (no third-party assets) into tests/fixtures.
import { chromium } from '@playwright/test';
const browser = await chromium.launch();
const page = await browser.newPage({ viewport: { width: 1600, height: 900 } });
await page.setContent(`<body style="margin:0"><div style="width:1600px;height:900px;position:relative;overflow:hidden;
 background:linear-gradient(120deg,#2b2118 0%,#5a3d24 45%,#a8784a 100%)">
 <div style="position:absolute;left:-120px;bottom:-60px;width:900px;height:260px;background:#1c140e;transform:rotate(-4deg);box-shadow:0 -20px 60px rgba(0,0,0,.4)"></div>
 <div style="position:absolute;left:180px;bottom:170px;width:520px;height:26px;background:#c9a27a;border-radius:4px;transform:rotate(-4deg)"></div>
 <div style="position:absolute;right:160px;top:120px;width:420px;height:420px;border-radius:50%;background:radial-gradient(circle,#ffe2b0 0%,rgba(255,200,120,.35) 45%,transparent 70%)"></div>
 ${Array.from({length:14},(_,i)=>`<div style="position:absolute;left:${900+i*38}px;top:0;width:6px;height:900px;background:rgba(255,230,190,${0.04+i*0.006});transform:skewX(-18deg)"></div>`).join('')}
</div></body>`);
await page.screenshot({ path: 'tests/fixtures/demo-hero.png' });
await page.setViewportSize({ width: 800, height: 600 });
await page.setContent(`<body style="margin:0"><div style="width:800px;height:600px;background:conic-gradient(from 200deg,#3e5a4a,#9bb5a0,#e9e2d0,#3e5a4a)"></div></body>`);
await page.screenshot({ path: 'tests/fixtures/sample-photo.png' });
await browser.close();
console.log('fixtures written');
