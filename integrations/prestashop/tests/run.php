<?php
// Pure checks of the module helpers: php tests/run.php (PHP 8.1+, no PrestaShop needed).
define('_PS_VERSION_', 'test');
define('_PS_CACHE_DIR_', sys_get_temp_dir() . '/');
require __DIR__ . '/../epiccms/src/Delivery.php';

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
exit($failed ? 1 : 0);
