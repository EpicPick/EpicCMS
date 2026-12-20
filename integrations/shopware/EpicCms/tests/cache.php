<?php declare(strict_types=1);
// Disposable Dockware only. This test configures a local fake Delivery server.
if (PHP_SAPI === 'cli-server') {
    file_put_contents(getenv('EPIC_VERSION_FILE') . '.hits', '.', FILE_APPEND);
    if (file_get_contents(getenv('EPIC_VERSION_FILE')) === 'down') {
        sleep(2);
        http_response_code(503);
        return;
    }
    $category = '/shopware/categories/a515ae260223466f8e37471d279e6406';
    if (str_ends_with((string) parse_url($_SERVER['REQUEST_URI'], PHP_URL_PATH), '/contents')) {
        header('Content-Type: application/json');
        echo json_encode(['data' => [['id' => '0190aaaa-0000-7000-8000-000000000004', 'path' => $category, 'type' => 'page']]]);
        return;
    }
    $path = $_GET['slug'] ?? '';
    $id = match ($path) {
        '/a' => '0190aaaa-0000-7000-8000-000000000001',
        $category => '0190aaaa-0000-7000-8000-000000000004',
        default => '0190aaaa-0000-7000-8000-000000000002',
    };
    echo '<epic-region data-epic-content="' . $id . '">version-' . file_get_contents(getenv('EPIC_VERSION_FILE')) . '</epic-region>';
    return;
}
if (PHP_SAPI !== 'cli' || getenv('EPIC_DISPOSABLE_SHOP') !== '1') {
    exit(1);
}
$file = tempnam(sys_get_temp_dir(), 'epic-');
putenv('EPIC_VERSION_FILE=' . $file);
file_put_contents($file, 'one');
$server = proc_open([PHP_BINARY, '-S', '127.0.0.1:19876', __FILE__], [], $pipes);
$secret = bin2hex(random_bytes(32));
$console = static function (string ...$args): void {
    $process = proc_open([PHP_BINARY, 'bin/console', ...$args], [], $pipes);
    if (proc_close($process) !== 0) {
        throw new RuntimeException('Failed: ' . implode(' ', $args));
    }
};
$hits = static fn (): int => strlen((string) @file_get_contents($file . '.hits'));
$webhook = static function (string $id, string $path) use ($secret): void {
    $body = json_encode(['type' => 'content.published', 'data' => ['contentId' => $id, 'path' => $path]], JSON_THROW_ON_ERROR);
    $time = time();
    $signature = hash_hmac('sha256', $time . '.' . $body, $secret);
    file_get_contents('http://localhost/epiccms/webhook', false, stream_context_create(['http' => [
        'method' => 'POST', 'content' => $body,
        'header' => "Content-Type: application/json\r\nepic-signature: t=$time,v1=$signature\r\n",
    ]]));
};
try {
    foreach (['cmsUrl' => 'http://127.0.0.1:19876', 'space' => 'test', 'deliveryToken' => bin2hex(random_bytes(16)), 'webhookSecret' => $secret, 'cacheTtl' => '300'] as $key => $value) {
        $process = proc_open([PHP_BINARY, 'bin/console', 'system:config:set', '--silent', 'EpicCms.config.' . $key, $value], [], $pipes);
        if (proc_close($process) !== 0) {
            throw new RuntimeException('Cannot configure ' . $key);
        }
    }
    $check = static function (string $path, string $version): void {
        $page = file_get_contents('http://localhost/epiccms/preview?epic_preview=test&path=' . rawurlencode($path));
        if (!str_contains((string) $page, 'version-' . $version . '</epic-region>')) {
            throw new RuntimeException('Incorrect cached version for ' . $path);
        }
    };
    $check('/a', 'one');
    $check('/b', 'one');
    file_put_contents($file, 'two');
    $check('/a', 'one');
    $body = json_encode(['type' => 'content.published', 'data' => ['contentId' => '0190aaaa-0000-7000-8000-000000000001', 'path' => '/a']], JSON_THROW_ON_ERROR);
    $time = time();
    $signature = hash_hmac('sha256', $time . '.' . $body, $secret);
    file_get_contents('http://localhost/epiccms/webhook', false, stream_context_create(['http' => [
        'method' => 'POST', 'content' => $body,
        'header' => "Content-Type: application/json\r\nepic-signature: t=$time,v1=$signature\r\n",
    ]]));
    $check('/a', 'two');
    $check('/b', 'one');
    echo "ok   signed webhook invalidated only /a\n";

    // Outage: fragments expire every second while Delivery answers 503 after 2 s.
    $console('system:config:set', '--silent', 'EpicCms.config.cacheTtl', '1');
    // A shared change reloads every fragment with the new lifetime (and its fallback copy).
    $webhook('0190aaaa-0000-7000-8000-000000000003', '/globals/theme');
    $check('/a', 'two');
    $check('/b', 'two');
    sleep(2);
    file_put_contents($file, 'down');
    $before = $hits();
    $check('/a', 'two');
    if ($hits() - $before !== 1) {
        throw new RuntimeException('Expected one call to the failing Delivery, got ' . ($hits() - $before));
    }
    sleep(2);
    $start = microtime(true);
    $check('/a', 'two');
    $check('/b', 'two');
    $elapsed = microtime(true) - $start;
    if ($hits() - $before !== 1) {
        throw new RuntimeException('Delivery was called during the pause');
    }
    printf("ok   last copies served during the pause without calling Delivery (%.2f s for two pages)\n", $elapsed);
    // A webhook comes from a reachable CMS: it lifts the pause.
    file_put_contents($file, 'three');
    $webhook('0190aaaa-0000-7000-8000-000000000002', '/b');
    $check('/b', 'three');
    $check('/a', 'three');
    echo "ok   webhook lifted the pause\n";

    // Category regions depend on the list of published /shopware/ paths: it has a fallback too.
    $navigation = static function (string $version): void {
        // A new query each time: the storefront HTTP cache must not answer for the plugin.
        $page = file_get_contents('http://localhost/navigation/a515ae260223466f8e37471d279e6406?epic=' . bin2hex(random_bytes(4)));
        if (!str_contains((string) $page, 'epiccms-category-region') || !str_contains((string) $page, 'version-' . $version . '</epic-region>')) {
            throw new RuntimeException('Expected the category region ' . $version);
        }
    };
    $navigation('three');
    // The path list lives at least 30 s, whatever the fragment lifetime.
    sleep(31);
    file_put_contents($file, 'down');
    $before = $hits();
    $navigation('three');
    if ($hits() - $before !== 1) {
        throw new RuntimeException('Expected one call to the failing Delivery, got ' . ($hits() - $before));
    }
    echo "ok   category region kept from the fallback path list during the outage\n";
    file_put_contents($file, 'four');
    $webhook('0190aaaa-0000-7000-8000-000000000004', '/shopware/categories/a515ae260223466f8e37471d279e6406');
    $navigation('four');
    echo "ok   category region refreshed by its webhook\n";
} finally {
    proc_terminate($server);
    proc_close($server);
    unlink($file);
    @unlink($file . '.hits');
}
