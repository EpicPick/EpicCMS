<?php declare(strict_types=1);
// Disposable Shopware 6.7 prod installation: two storefront domains, English and German.
if (getenv('EPIC_DISPOSABLE_SHOP') !== '1') {
    exit(1);
}
$ids = ['/a' => '0190aaaa-0000-7000-8000-000000000001', '/b' => '0190aaaa-0000-7000-8000-000000000002'];
if (PHP_SAPI === 'cli-server') {
    $locale = $_GET['locale'] ?? 'missing';
    $state = file_get_contents(getenv('EPIC_VERSION_FILE'));
    if ($state === 'down') {
        http_response_code(503);
        return;
    }
    $endpoint = parse_url($_SERVER['REQUEST_URI'], PHP_URL_PATH);
    if (str_ends_with($endpoint, '/render')) {
        $slug = $_GET['slug'];
        echo '<epic-region data-epic-content="' . $ids[$slug] . '">fixture-' . $locale . '-' . $state . '</epic-region>';
        return;
    }
    $pages = [];
    foreach ($ids as $path => $id) {
        $pages[$id] = compact('id', 'path', 'locale') + ['name' => 'Fixture ' . $locale . $path, 'type' => 'page'];
    }
    header('Content-Type: application/json');
    echo json_encode(['data' => $pages[basename($endpoint)] ?? array_values($pages)]);
    return;
}
function console(string ...$args): void
{
    $process = proc_open([PHP_BINARY, 'bin/console', ...$args], [], $pipes);
    if (proc_close($process) !== 0) {
        throw new RuntimeException('Failed: ' . $args[0]);
    }
}
$file = tempnam(sys_get_temp_dir(), 'epic-');
putenv('EPIC_VERSION_FILE=' . $file);
file_put_contents($file, 'one');
$server = proc_open([PHP_BINARY, '-S', '127.0.0.1:19876', __FILE__], [], $pipes);
$secret = bin2hex(random_bytes(32));
$channels = ['localhost:8897' => 'en-GB', '127.0.0.1:8897' => 'de-DE'];
$check = static function (string $path, string $version, bool $hit = false) use ($channels): void {
    foreach ($channels as $host => $locale) {
        $page = file_get_contents('http://localhost' . $path, false, stream_context_create(['http' => [
            'header' => "Host: $host\r\n", 'follow_location' => false,
        ]]));
        $age = preg_grep('/^Age: /i', $http_response_header);
        $seconds = (int) substr((string) reset($age), 5);
        if (!preg_match('/fixture-([a-zA-Z-]+)/', (string) $page, $m) || $m[1] !== "$locale-$version" || ($hit && $seconds < 1)) {
            throw new RuntimeException("Expected $locale-$version at $host$path, got " . ($m[1] ?? $http_response_header[0]) . ", age $seconds");
        }
        echo "ok $host$path $locale-$version age=$seconds\n";
    }
};
try {
    foreach (['cmsUrl' => 'http://127.0.0.1:19876', 'space' => 'test', 'deliveryToken' => bin2hex(random_bytes(16)), 'webhookSecret' => $secret, 'cacheTtl' => '2'] as $key => $value) {
        console('system:config:set', '--silent', 'EpicCms.config.' . $key, $value);
    }
    console('system:config:set', '--silent', '--json', 'EpicCms.config.syncPages', 'true');
    console('epiccms:sync-pages');
    console('cache:clear');
    $check('/a', 'one');
    $check('/b', 'one');
    file_put_contents($file, 'two');
    // Let both fragment TTLs expire while the HTTP pages remain fresh.
    sleep(3);
    $check('/a', 'one', true);
    $body = json_encode(['type' => 'content.published', 'data' => ['contentId' => $ids['/a'], 'path' => '/a']]);
    $time = time();
    $signature = hash_hmac('sha256', $time . '.' . $body, $secret);
    file_get_contents('http://localhost/epiccms/webhook', false, stream_context_create(['http' => [
        'method' => 'POST', 'content' => $body,
        'header' => "Host: localhost:8897\r\nContent-Type: application/json\r\nepic-signature: t=$time,v1=$signature\r\n",
    ]]));
    $check('/a', 'two');
    $check('/b', 'one', true);
    file_put_contents($file, 'down');
    $check('/b?epic_preview=test&path=/b', 'one');
    file_put_contents($file, 'recovered');
    $check('/b?epic_preview=test&path=/b', 'recovered');
} finally {
    proc_terminate($server);
    proc_close($server);
    unlink($file);
}
