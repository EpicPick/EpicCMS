<?php declare(strict_types=1);
// Disposable Dockware only. This test configures a local fake Delivery server.
if (PHP_SAPI === 'cli-server') {
    $path = $_GET['slug'] ?? '';
    $id = $path === '/a' ? '0190aaaa-0000-7000-8000-000000000001' : '0190aaaa-0000-7000-8000-000000000002';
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
try {
    foreach (['cmsUrl' => 'http://127.0.0.1:19876', 'space' => 'test', 'deliveryToken' => bin2hex(random_bytes(16)), 'webhookSecret' => $secret] as $key => $value) {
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
} finally {
    proc_terminate($server);
    proc_close($server);
    unlink($file);
}
