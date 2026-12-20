<?php

namespace EpicPick\Presta;

if (!defined('_PS_VERSION_')) {
    exit;
}

/** Only published fragments and metadata are cached. Theme cards are request-specific. */
final class Delivery
{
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

    public function invalidate(): void
    {
        // An in-flight render from the previous generation cannot repopulate the new cache.
        $this->write($this->directory . '/generation', bin2hex(random_bytes(16)));
    }

    private function cached(string $key, callable $load, bool $refresh = false): mixed
    {
        $file = $this->directory . '/' . hash('sha256', $key) . '.json';
        $generation = (string) @file_get_contents($this->directory . '/generation');
        $entry = json_decode((string) @file_get_contents($file), true);
        $valid = ($entry['generation'] ?? null) === $generation;
        $age = time() - ($entry['time'] ?? 0);
        if (!$refresh && $valid && $age < $this->ttl) {
            return $entry['value'];
        }
        try {
            $value = $load();
        } catch (\RuntimeException $error) {
            if (!$refresh && $valid && $age < 86400 && ($error->getCode() === 0 || $error->getCode() >= 500)) {
                return $entry['value'];
            }
            throw $error;
        }
        $this->write($file, json_encode(['generation' => $generation, 'time' => time(), 'value' => $value], JSON_THROW_ON_ERROR));
        return $value;
    }

    public function fragment(string $path, string $locale, bool $preview): string
    {
        $load = function () use ($path, $locale) {
            $html = $this->get('/render', ['slug' => $path, 'locale' => $locale, 'theme' => 0]);
            if ($html === null) {
                return '';
            }
            if (!str_starts_with($html, '<epic-region ') || !str_ends_with(rtrim($html), '</epic-region>')) {
                throw new \RuntimeException('Invalid fragment');
            }
            return $html;
        };
        return $preview ? $load() : $this->cached("fragment:$locale:$path", $load);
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
                    return $pages;
                }
                $query['cursor'] = $result['nextCursor'];
            }
            throw new \RuntimeException('Too many pages');
        }, $refresh);
    }
}
