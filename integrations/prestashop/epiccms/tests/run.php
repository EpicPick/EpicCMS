<?php
// Checks of the module helpers without PrestaShop: php tests/run.php (PHP 8.1+, curl).
// Not shipped in the module ZIP (package.php) and refused by tests/.htaccess.
if (PHP_SAPI !== 'cli') {
    exit(1);
}
define('_PS_VERSION_', 'test');
define('_PS_CACHE_DIR_', sys_get_temp_dir() . '/');
require __DIR__ . '/../src/Delivery.php';

use EpicPick\Presta\Delivery;

$failed = 0;
function check(bool $ok, string $what): void
{
    global $failed;
    echo ($ok ? 'ok   ' : 'FAIL ') . $what . PHP_EOL;
    $failed += $ok ? 0 : 1;
}

$secret = str_repeat('s', 32);
$body = '{"type":"content.published"}';
$sign = static fn (int $t, string $b = '{"type":"content.published"}') => "t=$t,v1=" . hash_hmac('sha256', $t . '.' . $b, $secret);
check(Delivery::signed($secret, $sign(time()), $body), 'valid signature accepted');
check(Delivery::signed($secret, 't=' . time() . ', v1=' . substr($sign(time()), strpos($sign(time()), 'v1=') + 3), $body), 'space after the comma accepted');
check(!Delivery::signed($secret, $sign(time() - 301), $body), 'expired timestamp refused');
check(!Delivery::signed($secret, $sign(time()), $body . ' '), 'altered body refused');
check(!Delivery::signed('', $sign(time()), $body), 'missing secret refused');
check(!Delivery::signed($secret, '', $body), 'missing header refused');
check(!Delivery::signed($secret, 'v1=' . str_repeat('a', 64) . ',t=' . time(), $body), 'malformed header refused');
check(Delivery::unavailable(503) && Delivery::unavailable(429) && !Delivery::unavailable(404) && !Delivery::unavailable(401), 'only 429 and 5xx pause Delivery calls');

// Cache, targeted invalidation and pause against a fake Delivery server.
$state = tempnam(sys_get_temp_dir(), 'epic-');
putenv('EPIC_FAKE_STATE=' . $state);
file_put_contents($state, 'one');
$port = 19000 + random_int(0, 900);
$server = proc_open([PHP_BINARY, '-S', "127.0.0.1:$port", __DIR__ . '/fake-delivery.php'], [['pipe', 'r'], ['file', '/dev/null', 'w'], ['file', '/dev/null', 'w']], $pipes);
usleep(300000);
$hits = static fn (): int => strlen((string) @file_get_contents($state . '.hits'));
$token = bin2hex(random_bytes(8));
$cache = new Delivery(1, "http://127.0.0.1:$port", 's', $token, 300);
$live = new Delivery(1, "http://127.0.0.1:$port", 's', $token, 0); // same directory, entries always expired
[$a, $b, $c] = ['0190aaaa-0000-7000-8000-00000000000a', '0190aaaa-0000-7000-8000-00000000000b', '0190aaaa-0000-7000-8000-00000000000c'];
$v = static fn (Delivery $d, string $path): string => preg_replace('~^<epic-region [^>]*>|</epic-region>$~', '', $d->fragment($path, 'fr-FR', false));
try {
    check($v($cache, '/a') === 'v-one' && $v($cache, '/b') === 'v-one' && $v($cache, '/new') === '', 'fragments and absence loaded');
    file_put_contents($state, 'two');
    $before = $hits();
    check($v($cache, '/a') === 'v-one' && $hits() === $before, 'fresh fragment served without a call');
    $cache->invalidate($a, '/a');
    check($v($cache, '/a') === 'v-two' && $v($cache, '/b') === 'v-one', 'webhook clears its content only');
    file_put_contents($state, 'three');
    $cache->invalidate($c, '/new');
    check($v($cache, '/new') === 'v-three' && $v($cache, '/b') === 'v-one', 'first publication clears the cached absence');
    $cache->invalidate($b, '/moved');
    check($v($cache, '/b') === 'v-three', 'moved content cleared by its id');
    file_put_contents($state, 'four');
    $cache->invalidate(null, '/globals/theme');
    check($v($cache, '/a') === 'v-four' && $v($cache, '/b') === 'v-four', 'shared theme clears everything');
    file_put_contents($state, 'down');
    $before = $hits();
    check($v($live, '/a') === 'v-four' && $hits() - $before === 1, 'last copy served after one failed call');
    $start = microtime(true);
    check($v($live, '/b') === 'v-four' && $v($live, '/a') === 'v-four' && $hits() - $before === 1, 'no call during the pause');
    check(microtime(true) - $start < 0.5, 'paused pages do not wait');
    file_put_contents($state, 'five');
    $live->invalidate($a, '/a');
    check($v($live, '/a') === 'v-five', 'webhook lifts the pause');
    $cache->invalidate($b, '/b');
    file_put_contents($state, 'down');
    try {
        $v($live, '/b');
        check(false, 'withdrawn content not served from the fallback');
    } catch (RuntimeException) {
        check(true, 'withdrawn content not served from the fallback');
    }
} finally {
    proc_terminate($server);
    proc_close($server);
    @unlink($state);
    @unlink($state . '.hits');
}
exit($failed ? 1 : 0);
