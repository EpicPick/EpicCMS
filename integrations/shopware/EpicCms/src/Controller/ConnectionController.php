<?php declare(strict_types=1);

namespace EpicPick\EpicCms\Controller;

use EpicPick\EpicCms\Region\Markup;
use EpicPick\EpicCms\Region\RegionClient;
use EpicPick\EpicCms\Region\Settings;
use Symfony\Component\HttpFoundation\JsonResponse;
use Symfony\Component\HttpFoundation\Request;
use Symfony\Component\Routing\Attribute\Route;

#[Route(defaults: ['_routeScope' => ['api'], '_acl' => ['system_config:read']])]
final class ConnectionController
{
    public function __construct(private readonly Settings $settings, private readonly RegionClient $client)
    {
    }

    #[Route(path: '/api/_action/epiccms/connection', name: 'api.action.epiccms.connection', methods: ['POST'])]
    public function __invoke(Request $request): JsonResponse
    {
        $input = $request->toArray();
        $channel = $input['salesChannelId'] ?? null;
        $path = isset($input['path']) && is_string($input['path']) ? Markup::path($input['path']) : null;
        if (isset($input['productNumber']) && is_string($input['productNumber'])) {
            $path = Markup::productPath($input['productNumber']);
        } elseif (isset($input['categoryId']) && is_string($input['categoryId'])) {
            $path = Markup::categoryPath($input['categoryId']);
        }
        if (($channel !== null && (!is_string($channel) || !preg_match('/^[a-f0-9]{32}$/D', $channel)))
            || (isset($input['path']) && $path === null)) {
            return new JsonResponse(['ok' => false], 400);
        }
        try {
            $data = $path === null
                ? $this->client->json($channel, '/contents', ['limit' => '1'])
                : $this->client->json($channel, '/content', ['slug' => $path, 'resolve' => '0']);
        } catch (\Throwable) {
            return new JsonResponse(['ok' => false]);
        }
        $base = $this->settings->publicCmsUrl($channel);
        if (!is_array($data['data'] ?? null) || Markup::origin($base) === null) {
            return new JsonResponse(['ok' => false]);
        }
        $url = $base . '/s/' . rawurlencode($this->settings->space($channel));
        if ($path !== null && isset($data['data']['id'])) {
            $url .= '/edit/' . rawurlencode($data['data']['id']);
        }

        return new JsonResponse(['ok' => true, 'url' => $url]);
    }
}
