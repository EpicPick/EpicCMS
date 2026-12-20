<?php

namespace App\Controller;

use App\Cms\Client;
use Symfony\Bundle\FrameworkBundle\Controller\AbstractController;
use Symfony\Component\HttpFoundation\Request;
use Symfony\Component\HttpFoundation\Response;
use Symfony\Component\Routing\Attribute\Route;

final class SiteController extends AbstractController
{
    public function __construct(private readonly Client $cms)
    {
    }

    /** HTML fragment of a saved draft, requested by the preview script with the editor token. */
    #[Route('/epic-preview', methods: ['POST'], priority: 10)]
    public function preview(Request $request): Response
    {
        $token = preg_replace('/^Bearer /', '', (string) $request->headers->get('Authorization'));
        $body = json_decode($request->getContent(), true);
        $id = is_array($body) ? ($body['contentId'] ?? null) : null;
        $locale = is_array($body) ? ($body['locale'] ?? null) : null;
        if ('' === $token || !is_string($id) || !preg_match('/^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$/i', $id)
            || !is_string($locale) || !preg_match('/^[A-Za-z]{2,3}(-[A-Za-z0-9]{2,8})*$/', $locale)) {
            return new Response('', 400);
        }
        $page = $this->cms->draft($id, $locale, $token);
        $response = $page
            ? $this->render('epic/fragment.html.twig', ['page' => $page])
            : new Response('', 404);
        $response->headers->set('Cache-Control', 'no-store');

        return $response;
    }

    #[Route('/{path}', requirements: ['path' => '.*'], methods: ['GET'])]
    public function page(Request $request, string $path = ''): Response
    {
        $theme = $this->cms->theme();
        if ($request->query->has('epic_preview')) {
            $response = $this->render('epic/preview.html.twig', [
                'cms' => $this->cms->publicOrigin(),
                'space' => $this->cms->space(),
                'site_blocks' => Client::SITE_BLOCKS,
                'theme' => $theme,
            ]);
            $response->headers->set('Cache-Control', 'no-store');
        } else {
            $page = $this->cms->published('/'.implode('/', array_map('rawurlencode', array_filter(explode('/', $path)))));
            $response = $page
                ? $this->render('epic/page.html.twig', ['page' => $page, 'theme' => $theme])
                : $this->render('epic/not_found.html.twig', ['theme' => $theme], new Response('', 404));
        }
        // The EpicCMS editor embeds the site in an iframe for the preview.
        $response->headers->set('Content-Security-Policy', "frame-ancestors 'self' ".$this->cms->publicOrigin());
        $response->headers->set('X-Content-Type-Options', 'nosniff');

        return $response;
    }
}
