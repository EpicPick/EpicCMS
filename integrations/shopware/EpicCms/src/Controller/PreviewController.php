<?php declare(strict_types=1);

namespace EpicPick\EpicCms\Controller;

use EpicPick\EpicCms\Region\Markup;
use Shopware\Core\System\SalesChannel\SalesChannelContext;
use Shopware\Storefront\Controller\StorefrontController;
use Shopware\Storefront\Page\GenericPageLoaderInterface;
use Symfony\Component\HttpFoundation\Request;
use Symfony\Component\HttpFoundation\Response;
use Symfony\Component\Routing\Attribute\Route;

/**
 * Preview URL to declare in EpicCMS: `https://shop/epiccms/preview`. The editor adds
 * `epic_preview`, `path` and `locale`; any content, draft included, is shown inside the
 * shop's header and footer. Outside the editor the route does not exist.
 */
#[Route(defaults: ['_routeScope' => ['storefront']])]
final class PreviewController extends StorefrontController
{
    public function __construct(private readonly GenericPageLoaderInterface $pages)
    {
    }

    #[Route(path: '/epiccms/preview', name: 'frontend.epiccms.preview', methods: ['GET'], defaults: ['_httpCache' => false])]
    public function preview(Request $request, SalesChannelContext $context): Response
    {
        $path = Markup::path((string) $request->query->get('path', '/'));
        if (!$request->query->has('epic_preview') || $path === null) {
            throw $this->createNotFoundException();
        }
        $locale = (string) $request->query->get('locale', '');

        return $this->renderStorefront('@EpicCms/storefront/page/epiccms/preview.html.twig', [
            'page' => $this->pages->load($request, $context),
            'epicPath' => $path,
            'epicLocale' => preg_match('/^[A-Za-z]{2,3}(-[A-Za-z0-9]{2,8})*$/', $locale) ? $locale : null,
        ]);
    }
}
