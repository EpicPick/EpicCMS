<?php
// Fake Delivery API for run.php: `php -S`, state and hit count in EPIC_FAKE_STATE(.hits).
if (PHP_SAPI !== 'cli-server' || !getenv('EPIC_FAKE_STATE')) {
    exit(1);
}
$state = getenv('EPIC_FAKE_STATE');
file_put_contents($state . '.hits', '.', FILE_APPEND);
$version = file_get_contents($state);
if ($version === 'down') {
    http_response_code(503);
    return;
}
$slug = $_GET['slug'] ?? '';
$ids = ['/a' => '0190aaaa-0000-7000-8000-00000000000a', '/b' => '0190aaaa-0000-7000-8000-00000000000b', '/new' => '0190aaaa-0000-7000-8000-00000000000c'];
if (!isset($ids[$slug]) || ($slug === '/new' && $version !== 'three')) {
    http_response_code(404);
    return;
}
echo '<epic-region data-epic-content="' . $ids[$slug] . '">v-' . $version . '</epic-region>';
