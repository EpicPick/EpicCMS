<?php declare(strict_types=1);

namespace EpicPick\EpicCms\Webhook;

/**
 * Verifies the `epic-signature` header of EpicCMS webhooks:
 * `t=<unix seconds>,v1=<hex HMAC-SHA256 of "<t>.<body>">`.
 */
final class Signature
{
    public const TOLERANCE = 300;

    public static function verify(string $secret, ?string $header, string $body, ?int $now = null): bool
    {
        if ($secret === '' || $header === null || $header === '') {
            return false;
        }
        $parts = [];
        foreach (explode(',', $header) as $kv) {
            [$k, $v] = array_pad(explode('=', trim($kv), 2), 2, '');
            $parts[$k] = $v;
        }
        $t = $parts['t'] ?? '';
        $sig = $parts['v1'] ?? '';
        if (!ctype_digit($t) || !preg_match('/^[0-9a-f]{64}$/', $sig)) {
            return false;
        }
        if (abs(($now ?? time()) - (int) $t) > self::TOLERANCE) {
            return false;
        }

        return hash_equals(hash_hmac('sha256', $t . '.' . $body, $secret), $sig);
    }
}
