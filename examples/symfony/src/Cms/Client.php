<?php

namespace App\Cms;

use Symfony\Contracts\HttpClient\HttpClientInterface;

/** Reads EpicCMS. The delivery token never leaves the server. */
final class Client
{
    /** Blocks rendered by templates/epic/blocks.html.twig, with their schema versions. */
    public const SITE_BLOCKS = [
        'hero' => [1], 'text' => [1], 'cards' => [1], 'card' => [1], 'faq' => [1], 'faq_item' => [1],
        'site_theme' => [1],
    ];

    public function __construct(
        private readonly HttpClientInterface $http,
        private readonly string $publicUrl,
        private readonly string $apiUrl,
        private readonly string $space,
        private readonly string $deliveryToken,
        private readonly string $locale,
    ) {
    }

    public function publicOrigin(): string
    {
        $u = parse_url($this->publicUrl);

        return $u['scheme'].'://'.$u['host'].(isset($u['port']) ? ':'.$u['port'] : '');
    }

    public function space(): string
    {
        return $this->space;
    }

    /** Published page (Delivery API), or null if it does not exist or is not published. */
    public function published(string $path): ?array
    {
        if ('' === $this->deliveryToken) {
            throw new \RuntimeException('EPICCMS_DELIVERY_TOKEN is missing (see .env.dist)');
        }

        return $this->get(
            sprintf('/delivery/v1/%s/content', rawurlencode($this->space)),
            ['slug' => $path, 'locale' => $this->locale, 'resolve' => 1],
            $this->deliveryToken,
        );
    }

    /** Saved draft (Preview API) with the short-lived token handed over by the editor. */
    public function draft(string $contentId, string $locale, string $previewToken): ?array
    {
        return $this->get(
            sprintf('/preview/v1/%s/contents/%s', rawurlencode($this->space), rawurlencode($contentId)),
            ['locale' => $locale],
            $previewToken,
        );
    }

    public function theme(): ?array
    {
        $theme = $this->get(
            sprintf('/delivery/v1/%s/content', rawurlencode($this->space)),
            ['slug' => '/globals/theme', 'locale' => $this->locale],
            $this->deliveryToken,
            'site_theme',
        );

        return $theme['content'] ?? null;
    }

    private function get(string $path, array $query, string $token, string $type = 'page'): ?array
    {
        $response = $this->http->request('GET', rtrim($this->apiUrl, '/').$path, [
            'query' => $query,
            'auth_bearer' => $token,
            'max_redirects' => 0,
        ]);
        $status = $response->getStatusCode();
        if (401 === $status || 403 === $status || 404 === $status) {
            return null;
        }
        $data = $response->toArray()['data'] ?? null;

        return is_array($data) && $type === ($data['type'] ?? null) ? $data : null;
    }
}
