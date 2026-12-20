<?php declare(strict_types=1);
// Tests of the plugin's pure helpers, without Shopware:
//   docker run --rm -v "$PWD/integrations/shopware/EpicCms:/p" -w /p php:8.4-fpm-bookworm php tests/run.php

require __DIR__ . '/../src/Region/Markup.php';
require __DIR__ . '/../src/Region/RegionClient.php';
require __DIR__ . '/../src/Webhook/Signature.php';
require __DIR__ . '/../src/Sync/PagePlan.php';

use EpicPick\EpicCms\Region\Markup;
use EpicPick\EpicCms\Region\RegionClient;
use EpicPick\EpicCms\Webhook\Signature;
use EpicPick\EpicCms\Sync\PagePlan;

$failures = 0;
function check(bool $ok, string $what): void
{
    global $failures;
    echo ($ok ? 'ok   ' : 'FAIL ') . $what . PHP_EOL;
    $failures += $ok ? 0 : 1;
}

// Markup produced by the CMS for a products block (see crates/delivery/tests/golden).
$bol = '0123456789abcdef0123456789abcdef';
$region = '<epic-region data-epic-space="shop" data-epic-content="c1"><template shadowrootmode="open"><div class="epic-root">'
    . '<article class="product" data-epic-product="' . $bol . '" data-epic-block-id="0190-a" data-epic-component="Produit" id="b-1"><slot name="product-0190-a"><a class="product-link" href="/detail/' . $bol . '">Bol</a></slot></article>'
    . '<article class="product" data-epic-block-id="0190-b" data-epic-component="Produit" id="b-2"><slot name="product-0190-b"></slot></article>'
    . '</div></template></epic-region>';

check(Markup::productSlots($region) === ['product-0190-a' => $bol], 'product slots with a valid id only');
$id = '0190aaaa-0000-7000-8000-000000000001';
$tags = RegionClient::invalidationTags($id, '/new');
check((bool) array_intersect($tags, RegionClient::tags('/old', str_replace('c1', $id, $region))), 'moved page invalidated by id');
check((bool) array_intersect($tags, RegionClient::tags('/new', null)), 'first publication invalidates missing region');
check(!array_intersect($tags, RegionClient::tags('/other', null)), 'unrelated page kept');
check(in_array(RegionClient::TAG, RegionClient::invalidationTags($id, '/globals/theme'), true), 'shared theme invalidates all');
check(in_array('epiccms-pause', $tags, true) && in_array('epiccms-pause', RegionClient::invalidationTags(null, null), true), 'every webhook lifts the failure pause');
check(RegionClient::unavailable(503) && RegionClient::unavailable(429) && !RegionClient::unavailable(404) && !RegionClient::unavailable(401) && !RegionClient::unavailable(200), 'only 429 and 5xx pause Delivery calls');
$grid = '<div class="category-products" data-epic-category="' . $bol . '" data-epic-limit="99" data-epic-order="price-asc"><slot name="category-abc">';
check(Markup::categorySlots($grid) === ['category-abc' => [$bol, 24, 'price-asc']], 'bounded category listing');
$sales = '<div class="category-products" data-epic-collection="sale" data-epic-limit="4"><slot name="category-sale">';
check(Markup::categorySlots($sales) === ['category-sale' => [null, 4, 'sale']], 'dynamic sale collection');
check(Markup::categorySlots(str_replace('sale', 'unknown', $sales)) === [], 'reject unknown collections');
check(str_contains(Markup::withSlots($region, ['category-abc' => 'cards']), 'slot="category-abc"'), 'category projection');
$filled = Markup::withSlots($region, ['product-0190-a' => '<div class="card product-box">Bol 12 €</div>', 'bad"slot' => 'x']);
check(str_ends_with($filled, '</template><div slot="product-0190-a" class="epic-product-box"><div class="card product-box">Bol 12 €</div></div></epic-region>'), 'boxes go to the light DOM before </epic-region>');
check(!str_contains($filled, 'bad"slot'), 'invalid slot names are dropped');
check(Markup::withSlots($region, []) === $region, 'no boxes, unchanged');
check(Markup::withSlots('<p>x</p>', ['product-a' => 'y']) === '<p>x</p>', 'not a region, unchanged');

check(Markup::withPath($region, '/a"b') === '<epic-region data-epic-path="/a&quot;b" data-epic-space="shop"' . substr($region, strlen('<epic-region data-epic-space="shop"')), 'path attribute is escaped');
check(Markup::emptyRegion('shop', '/x<y', 'body') === '<epic-region data-epic-space="shop" data-epic-path="/x&lt;y" data-epic-field="body"></epic-region>', 'empty region for unpublished content');

check(Markup::path('promo/noel') === '/promo/noel', 'path gets a leading slash');
foreach (['/a/../b', '/a?x=1', "/a\nb", '/a b', '/#x'] as $bad) {
    check(Markup::path($bad) === null, 'refused path ' . json_encode($bad));
}
check(Markup::renderUrl('https://cms.test/', 'my shop', '/promo/noël', 'fr-FR', 'body', false)
    === 'https://cms.test/delivery/v1/my%20shop/render?slug=%2Fpromo%2Fno%C3%ABl&field=body&locale=fr-FR&theme=0', 'render URL is encoded');
check(Markup::origin('https://cms.test:8443/admin') === 'https://cms.test:8443', 'CMS origin');
check(Markup::origin('javascript:alert(1)') === null, 'no origin for other schemes');

$secret = 'whsec_test';
$body = '{"type":"content.published"}';
$t = 1_766_000_000;
$header = 't=' . $t . ',v1=' . hash_hmac('sha256', $t . '.' . $body, $secret);
check(Signature::verify($secret, $header, $body, $t + 10), 'valid signature');
check(!Signature::verify($secret, $header, $body . ' ', $t), 'body changed');
check(!Signature::verify($secret, $header, $body, $t + 301), 'too old');
check(!Signature::verify('', $header, $body, $t), 'no secret configured');
check(!Signature::verify($secret, 't=abc,v1=00', $body, $t), 'malformed header');
check(!Signature::verify($secret, null, $body, $t), 'missing header');

// Product and category regions
check(Markup::slug('SWDEMO10007.1') === 'swdemo10007-1' && Markup::slug('  Été / Noël ') === 'ete-noel', 'slug matches EpicCMS paths');
check(Markup::productPath('SW-10007.1') === '/shopware/products/sw-10007-1' && Markup::productPath('..') === null, 'product region path');
check(Markup::categoryPath('A1B2C3D4E5F6A7B8C9D0E1F2A3B4C5D6') === '/shopware/categories/a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6' && Markup::categoryPath('../x') === null, 'category region path');

// Page synchronisation (landing pages)
$cid = '01a29434-adad-7521-91a1-085c598ce29f';
check(PagePlan::id('landing', $cid) === md5('epiccms:landing:' . $cid) && strlen(PagePlan::id('landing', $cid)) === 32, 'deterministic 32-hex ids');
check(PagePlan::id('landing', $cid) !== PagePlan::id('cms-page', $cid), 'one id per purpose');
check(PagePlan::eligible('/promo/christmas', '/') && PagePlan::eligible('/promo/christmas', '/promo/') && PagePlan::eligible('/promo', '/promo/'), 'paths under the prefix');
check(!PagePlan::eligible('/promotion', '/promo/') && !PagePlan::eligible('/globals/theme', '/') && !PagePlan::eligible('/shopware/products/SW1', '/'), 'globals, product regions and other prefixes are skipped');
check(PagePlan::seoPath('/promo/christmas/') === 'promo/christmas' && PagePlan::seoPath('/') === null && PagePlan::seoPath('/a b') === null, 'SEO path keeps segments, skips home');
$t = PagePlan::translation(['name' => 'Noël', 'path' => '/promo/noel', 'content' => ['title' => 'Cadeaux'], 'seo' => ['description' => 'Idées cadeaux']]);
check($t === ['name' => 'Noël', 'url' => 'promo/noel', 'metaTitle' => 'Cadeaux', 'metaDescription' => 'Idées cadeaux'], 'translation with SEO fallbacks');
$layout = PagePlan::layout($cid, 'Noël', ['de' => '/aktion/weihnachten', 'sys' => '/promo/noel'], 'sys');
$slot = $layout['sections'][0]['blocks'][0]['slots'][0];
check($layout['type'] === 'landingpage' && $layout['locked'] === true && $slot['type'] === 'epic-region', 'locked landing layout with one region');
check($slot['translations']['de']['config']['path']['value'] === '/aktion/weihnachten' && $slot['translations']['sys']['config']['path']['value'] === '/promo/noel', 'region path per language');

echo $failures === 0 ? "all passed\n" : "$failures failed\n";
exit($failures === 0 ? 0 : 1);
