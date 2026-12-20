<?php declare(strict_types=1);

namespace EpicPick\EpicCms;

use Shopware\Core\Framework\Plugin;

/**
 * EpicCMS regions for Shopware storefronts (ADR-010).
 *
 * The CMS renders published content as an <epic-region> fragment; this plugin fetches
 * it server-side with a delivery token, fills its product slots with the theme's own
 * product boxes, and lets the EpicCMS editor preview drafts inside the storefront.
 */
class EpicCms extends Plugin
{
}
