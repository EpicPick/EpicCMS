<?php declare(strict_types=1);

namespace EpicPick\EpicCms\Sync;

use EpicPick\EpicCms\Region\RegionClient;
use EpicPick\EpicCms\Region\Settings;
use Shopware\Core\Content\Seo\SeoUrlPersister;
use Shopware\Core\Defaults;
use Shopware\Core\Framework\Context;
use Shopware\Core\Framework\DataAbstractionLayer\EntityRepository;
use Shopware\Core\Framework\DataAbstractionLayer\Search\Criteria;
use Shopware\Core\Framework\DataAbstractionLayer\Search\Filter\EqualsFilter;
use Shopware\Core\Framework\DataAbstractionLayer\Search\Filter\NotFilter;
use Shopware\Core\System\SalesChannel\SalesChannelEntity;

/**
 * Creates and updates one Shopware landing page per published EpicCMS page, with the
 * same path as in EpicCMS (a modified, canonical SEO URL) and its SEO title and
 * description. Pages withdrawn from EpicCMS are deactivated, never deleted.
 */
final class PageSync
{
    public const ROUTE = 'frontend.landing.page';
    public const MARKER = 'epiccms_content_id';
    private const STOREFRONT = '8a243080f92e4c719546314b577cf82b';

    public function __construct(
        private readonly RegionClient $client,
        private readonly Settings $settings,
        private readonly EntityRepository $salesChannels,
        private readonly EntityRepository $landingPages,
        private readonly SeoUrlPersister $seoUrls,
    ) {
    }

    /** @return array{synced: int, deactivated: int} */
    public function syncAll(Context $context): array
    {
        $byContent = [];
        $channels = $this->channels($context);
        if ($channels === []) {
            return ['synced' => 0, 'deactivated' => 0];
        }
        foreach ($channels as $channel) {
            foreach ($this->languages($channel) as $languageId => $locale) {
                foreach ($this->published($channel->getId(), $locale) as $content) {
                    $byContent[$content['id']][$channel->getId()][$languageId] = $content;
                }
            }
        }
        foreach ($byContent as $contentId => $perChannel) {
            $this->upsert((string) $contentId, $perChannel, $channels, $context);
        }
        $deactivated = 0;
        foreach ($this->ours($context) as $id => $contentId) {
            if (!isset($byContent[$contentId])) {
                $this->deactivate($id, $context);
                ++$deactivated;
            }
        }

        return ['synced' => count($byContent), 'deactivated' => $deactivated];
    }

    /** Synchronises one content after a webhook: created, updated or deactivated. */
    public function syncContent(string $contentId, Context $context): bool
    {
        if (!preg_match('/^[0-9a-f-]{36}$/i', $contentId)) {
            return false;
        }
        $channels = $this->channels($context);
        if ($channels === []) {
            return false;
        }
        $perChannel = [];
        foreach ($channels as $channel) {
            foreach ($this->languages($channel) as $languageId => $locale) {
                $data = $this->client->json($channel->getId(), '/contents/' . $contentId, ['locale' => $locale, 'fallback' => 'none', 'resolve' => '0']);
                $content = $data['data'] ?? null;
                if (is_array($content) && $this->eligible($channel->getId(), $content)) {
                    $perChannel[$channel->getId()][$languageId] = $content;
                }
            }
        }
        if ($perChannel === []) {
            $this->deactivate(PagePlan::id('landing', $contentId), $context);

            return false;
        }
        $this->upsert($contentId, $perChannel, $channels, $context);

        return true;
    }

    /**
     * @param array<string, array<string, array<string, mixed>>> $perChannel channel => language => content
     * @param array<string, SalesChannelEntity> $channels
     */
    private function upsert(string $contentId, array $perChannel, array $channels, Context $context): void
    {
        $byLanguage = array_merge(...array_values($perChannel));
        $translations = [];
        $paths = [];
        foreach ($byLanguage as $languageId => $content) {
            $translations[$languageId] = PagePlan::translation($content);
            $paths[$languageId] = (string) $content['path'];
        }
        $translations[Defaults::LANGUAGE_SYSTEM] ??= reset($translations);
        $first = reset($translations);
        $id = PagePlan::id('landing', $contentId);
        $this->landingPages->upsert([[
            'id' => $id,
            'active' => true,
            'salesChannels' => array_map(static fn (string $c): array => ['id' => $c], array_keys($perChannel)),
            'translations' => $translations,
            'customFields' => [self::MARKER => $contentId],
            'cmsPage' => PagePlan::layout($contentId, $first['name'], $paths, Defaults::LANGUAGE_SYSTEM),
        ]], $context);

        foreach ($perChannel as $channelId => $languages) {
            $channel = $channels[$channelId] ?? null;
            if ($channel === null) {
                continue;
            }
            foreach ($languages as $languageId => $content) {
                $seo = PagePlan::seoPath((string) $content['path']);
                if ($seo === null) {
                    continue;
                }
                $languageContext = new Context($context->getSource(), [], Defaults::CURRENCY, [$languageId, Defaults::LANGUAGE_SYSTEM]);
                $this->seoUrls->updateSeoUrls($languageContext, self::ROUTE, [$id], [[
                    'foreignKey' => $id,
                    'pathInfo' => '/landingPage/' . $id,
                    'seoPathInfo' => $seo,
                    'isCanonical' => true,
                    'isModified' => true,
                    'salesChannelId' => $channelId,
                ]], $channel);
            }
        }
    }

    private function deactivate(string $landingPageId, Context $context): void
    {
        $exists = $this->landingPages->searchIds(new Criteria([$landingPageId]), $context)->getTotal() > 0;
        if ($exists) {
            $this->landingPages->update([['id' => $landingPageId, 'active' => false]], $context);
        }
    }

    /** @return array<string, string> landing page id => EpicCMS content id */
    private function ours(Context $context): array
    {
        $criteria = new Criteria();
        $criteria->addFilter(new NotFilter(NotFilter::CONNECTION_AND, [new EqualsFilter('customFields', null)]));
        $out = [];
        foreach ($this->landingPages->search($criteria, $context)->getEntities() as $page) {
            $contentId = $page->getCustomFields()[self::MARKER] ?? null;
            if (is_string($contentId) && $page->getId() === PagePlan::id('landing', $contentId)) {
                $out[$page->getId()] = $contentId;
            }
        }

        return $out;
    }

    /** @return array<string, SalesChannelEntity> storefront channels with page sync enabled */
    private function channels(Context $context): array
    {
        $criteria = new Criteria();
        $criteria->addFilter(new EqualsFilter('typeId', self::STOREFRONT));
        $criteria->addAssociation('domains.language.locale');
        $out = [];
        foreach ($this->salesChannels->search($criteria, $context)->getEntities() as $channel) {
            if ($this->settings->syncPages($channel->getId()) && $this->settings->configured($channel->getId())) {
                $out[$channel->getId()] = $channel;
            }
        }

        return $out;
    }

    /** @return array<string, string> languageId => EpicCMS locale */
    private function languages(SalesChannelEntity $channel): array
    {
        $out = [];
        foreach ($channel->getDomains() ?? [] as $domain) {
            $code = $domain->getLanguage()?->getLocale()?->getCode();
            $locale = $this->settings->locale($channel->getId(), $code);
            if ($locale !== null) {
                $out[$domain->getLanguageId()] = $locale;
            }
        }

        return $out;
    }

    /** @return list<array<string, mixed>> published pages of a locale under the sync prefix */
    private function published(string $channelId, string $locale): array
    {
        $out = [];
        $cursor = null;
        for ($page = 0; $page < 50; ++$page) {
            $query = ['type' => $this->settings->syncType($channelId), 'locale' => $locale, 'limit' => '100'];
            if ($cursor !== null) {
                $query['cursor'] = $cursor;
            }
            // A partial listing must never be treated as a mass withdrawal.
            $res = $this->client->json($channelId, '/contents', $query);
            if (!is_array($res['data'] ?? null)) {
                throw new \RuntimeException('EpicCMS page sync: missing listing');
            }
            foreach ($res['data'] ?? [] as $content) {
                if (is_array($content) && ($content['locale'] ?? null) === $locale && $this->eligible($channelId, $content)) {
                    $out[] = $content;
                }
            }
            $cursor = $res['nextCursor'] ?? null;
            if (!is_string($cursor) || $cursor === '') {
                return $out;
            }
        }

        throw new \RuntimeException('EpicCMS page sync: pagination limit reached');
    }

    /** @param array<string, mixed> $content */
    private function eligible(string $channelId, array $content): bool
    {
        $path = (string) ($content['path'] ?? '');

        return is_string($content['id'] ?? null)
            && ($content['type'] ?? null) === $this->settings->syncType($channelId)
            && PagePlan::eligible($path, $this->settings->syncPrefix($channelId))
            && PagePlan::seoPath($path) !== null;
    }
}
