<?php declare(strict_types=1);
// Run inside Dockware with demo data. The domain must match the storefront.
$host = getenv('SHOP_HOST') ?: 'localhost';
$category = 'a515ae260223466f8e37471d279e6406';
foreach (['topseller', 'newest', 'price-asc', 'price-desc', 'name-asc'] as $order) {
    $request = stream_context_create(['http' => [
        'method' => 'POST',
        'header' => "Host: $host\r\nContent-Type: application/json\r\n",
        'content' => json_encode(['category-demo' => ['id' => $category, 'limit' => 3, 'order' => $order]], JSON_THROW_ON_ERROR),
        'timeout' => 30,
    ]]);
    $response = file_get_contents('http://localhost/epiccms/boxes', false, $request);
    $cards = json_decode((string) $response, true, 8, JSON_THROW_ON_ERROR)['category-demo'] ?? '';
    if (substr_count($cards, 'class="card product-box') !== 3 || !str_contains($cards, 'product-price')) {
        throw new RuntimeException('Expected three priced theme cards: ' . $order);
    }
    echo "ok   $order\n";
}
foreach (['newest', 'topseller', 'sale'] as $collection) {
    $request = stream_context_create(['http' => [
        'method' => 'POST', 'header' => "Host: $host\r\nContent-Type: application/json\r\n",
        'content' => json_encode(['category-auto' => ['collection' => $collection, 'limit' => 3]], JSON_THROW_ON_ERROR),
        'timeout' => 30,
    ]]);
    $response = file_get_contents('http://localhost/epiccms/boxes', false, $request);
    $cards = json_decode((string) $response, true, 8, JSON_THROW_ON_ERROR)['category-auto'] ?? '';
    $count = substr_count($cards, 'class="card product-box');
    if ($collection === 'sale' ? $count !== substr_count($cards, 'class="list-price-price') : $count !== 3) {
        throw new RuntimeException('Unexpected product collection ' . $collection);
    }
    echo "ok   $collection: $count cards\n";
}
