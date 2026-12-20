<?php

namespace EpicPick\Presta;

if (!defined('_PS_VERSION_')) {
    exit;
}

/**
 * Only published fragments and metadata are cached. Theme cards are request-specific.
 * A webhook invalidates the entries of one content and one path (or everything for the
 * shared theme). After a failure (network, timeout, 429, 5xx) Delivery is left alone for
 * PAUSE seconds and the last copies are served; a webhook lifts the pause.
 */
final class Delivery
{
    public const PAUSE = 30;

    private string $directory;
    private string $endpoint;

    public function __construct(int $shop, string $url, string $space, private string $token, private int $ttl)
    {
        $this->endpoint = $url . '/delivery/v1/' . rawurlencode($space);
        $this->directory = _PS_CACHE_DIR_ . 'epiccms/' . $shop . '-' . hash('sha256', $this->endpoint . "\0" . $token);
    }

    public static function signed(string $secret, string $header, string $body): bool
    {
        if ($secret === '' || !preg_match('/^t=(\d{1,12}),\s*v1=([a-f0-9]{64})$/D', $header, $parts)
            || abs(time() - (int) $parts[1]) > 300) {
            return false;
        }
        return hash_equals(hash_hmac('sha256', $parts[1] . '.' . $body, $secret), $parts[2]);
    }

    private function get(string $route, array $query): ?string
    {
        if ((int) @file_get_contents($this->directory . '/pause') > time()) {
            throw new \RuntimeException('Delivery paused after a failure');
        }
        try {
            return $this->request($route, $query);
        } catch (\RuntimeException $error) {
            if ($error->getCode() === 0 || self::unavailable($error->getCode())) {
                try {
                    $this->write($this->directory . '/pause', (string) (time() + self::PAUSE));
                } catch (\RuntimeException) {
                }
            }
            throw $error;
        }
    }

    /** Statuses after which Delivery is left alone for a while (not 4xx: those are answers). */
    public static function unavailable(int $status): bool
    {
        return $status === 429 || $status >= 500;
    }

    private function request(string $route, array $query): ?string
    {
        $request = curl_init($this->endpoint . $route . '?' . http_build_query($query, '', '&', PHP_QUERY_RFC3986));
        $body = '';
        curl_setopt_array($request, [
            CURLOPT_HTTPHEADER => ['Authorization: Bearer ' . $this->token, 'Accept: ' . ($route === '/render' ? 'text/html' : 'application/json')],
            CURLOPT_FOLLOWLOCATION => false, CURLOPT_CONNECTTIMEOUT => 2, CURLOPT_TIMEOUT => 4,
            CURLOPT_PROTOCOLS => CURLPROTO_HTTPS | CURLPROTO_HTTP,
            CURLOPT_WRITEFUNCTION => static function ($handle, $chunk) use (&$body) {
                if (strlen($body) + strlen($chunk) > 4000000) {
                    return 0;
                }
                $body .= $chunk;
                return strlen($chunk);
            },
        ]);
        if (!curl_exec($request)) {
            throw new \RuntimeException('Delivery unavailable');
        }
        $status = curl_getinfo($request, CURLINFO_RESPONSE_CODE);
        if ($status === 404 && $route === '/render') {
            return null;
        }
        if ($status !== 200) {
            throw new \RuntimeException('Delivery HTTP error', $status);
        }
        return $body;
    }

    private function write(string $file, string $data): void
    {
        if (!is_dir($this->directory) && !@mkdir($this->directory, 0700, true) && !is_dir($this->directory)) {
            throw new \RuntimeException('Cache unavailable');
        }
        $tmp = $file . '.' . bin2hex(random_bytes(8));
        if (@file_put_contents($tmp, $data) !== strlen($data) || !@rename($tmp, $file)) {
            @unlink($tmp);
            throw new \RuntimeException('Cache unavailable');
        }
    }

    /**
     * Entries of a content and of a path, or every entry without a valid content id and
     * path (shared theme, unknown event). Page indexes are always reloaded.
     */
    public function invalidate(?string $id = null, ?string $path = null): void
    {
        @unlink($this->directory . '/pause');
        if (!is_string($id) || !preg_match('/^[a-f0-9-]{36}$/D', $id) || !is_string($path)
            || !str_starts_with($path, '/') || str_starts_with($path, '/globals/')) {
            // An in-flight render from the previous generation cannot repopulate the new cache.
            $this->write($this->directory . '/generation', bin2hex(random_bytes(16)));
            return;
        }
        // Marks are compared with the time a load started: a render begun before the
        // publication is not kept, even if it is written after the webhook.
        $now = sprintf('%.6F', microtime(true));
        foreach (['id:' . strtolower($id), 'path:' . $path, 'pages'] as $mark) {
            $this->write($this->mark($mark), $now);
        }
    }

    private function mark(string $key): string
    {
        return $this->directory . '/mark-' . hash('sha256', $key);
    }

    /** False once a webhook marked one of the entry's keys after its load started. */
    private function current(array $entry): bool
    {
        foreach ($entry['marks'] ?? [] as $key) {
            if (!is_string($key) || (float) @file_get_contents($this->mark($key)) >= (float) ($entry['time'] ?? 0)) {
                return false;
            }
        }
        return true;
    }

    /** @param callable(): array{mixed, list<string>} $load value and invalidation keys */
    private function cached(string $key, callable $load, bool $refresh = false): mixed
    {
        $file = $this->directory . '/' . hash('sha256', $key) . '.json';
        $generation = (string) @file_get_contents($this->directory . '/generation');
        $entry = json_decode((string) @file_get_contents($file), true);
        $valid = is_array($entry) && ($entry['generation'] ?? null) === $generation && $this->current($entry);
        $age = microtime(true) - (float) ($entry['time'] ?? 0);
        if (!$refresh && $valid && $age < $this->ttl) {
            return $entry['value'];
        }
        $started = microtime(true);
        try {
            [$value, $marks] = $load();
        } catch (\RuntimeException $error) {
            if (!$refresh && $valid && $age < 86400 && ($error->getCode() === 0 || self::unavailable($error->getCode()))) {
                return $entry['value'];
            }
            throw $error;
        }
        $this->write($file, json_encode(['generation' => $generation, 'time' => $started, 'marks' => $marks, 'value' => $value], JSON_THROW_ON_ERROR));
        return $value;
    }

    public function fragment(string $path, string $locale, bool $preview): string
    {
        $load = function () use ($path, $locale): array {
            $html = $this->get('/render', ['slug' => $path, 'locale' => $locale, 'theme' => 0]);
            if ($html === null) {
                // An absence is cached too: the first publication at this path clears it.
                return ['', ['path:' . $path]];
            }
            if (!str_starts_with($html, '<epic-region ') || !str_ends_with(rtrim($html), '</epic-region>')) {
                throw new \RuntimeException('Invalid fragment');
            }
            $marks = ['path:' . $path];
            if (preg_match('/^<epic-region [^>]*\bdata-epic-content="([a-f0-9-]{36})"/', $html, $id)) {
                $marks[] = 'id:' . $id[1];
            }
            return [$html, $marks];
        };
        return $preview ? $load()[0] : $this->cached("fragment:$locale:$path", $load);
    }

    /** Replace a language index only after all pages have been fetched. */
    public function pages(string $locale, bool $refresh = false): array
    {
        return $this->cached("pages:$locale", function () use ($locale) {
            $pages = [];
            $query = ['type' => 'page', 'locale' => $locale, 'limit' => 50, 'resolve' => 0];
            for ($n = 0; $n < 50; ++$n) {
                $result = json_decode($this->get('/contents', $query), true);
                if (!is_array($result['data'] ?? null) || !array_is_list($result['data'])) {
                    throw new \RuntimeException('Missing page list');
                }
                foreach ($result['data'] as $page) {
                    $path = $page['path'] ?? '';
                    if (($page['locale'] ?? null) !== $locale || ($page['type'] ?? null) !== 'page'
                        || !preg_match('~^/(?:campagnes/[a-z0-9_-]+(?:/[a-z0-9_-]+)*|prestashop/(?:products|categories)/[1-9]\d*)$~D', $path)
                        || !preg_match('/^[a-f0-9-]{36}$/D', $page['id'] ?? '')) {
                        continue;
                    }
                    $seo = is_array($page['seo'] ?? null) ? $page['seo'] : [];
                    $text = static fn (mixed ...$values): string => (string) current(array_filter($values, 'is_string') ?: ['']);
                    $pages[$path] = [
                        'id' => $page['id'],
                        'title' => mb_substr($text($seo['title'] ?? null, $page['content']['title'] ?? null, $page['name'] ?? null), 0, 255),
                        'description' => mb_substr($text($seo['description'] ?? null), 0, 512),
                        'robots' => str_contains(strtolower($text($seo['robots'] ?? null)), 'noindex') ? 'noindex' : 'index',
                    ];
                }
                if (empty($result['nextCursor'])) {
                    return [$pages, ['pages']];
                }
                $query['cursor'] = $result['nextCursor'];
            }
            throw new \RuntimeException('Too many pages');
        }, $refresh);
    }
}
