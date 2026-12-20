<?php

use EpicPick\Presta\Delivery;

if (!defined('_PS_VERSION_')) {
    exit;
}

/** Signed EpicCMS webhook: a publication or a withdrawal starts a new cache generation. */
class EpiccmsWebhookModuleFrontController extends ModuleFrontController
{
    public function postProcess()
    {
        header('Cache-Control: no-store');
        $body = (string) file_get_contents('php://input', false, null, 0, 65537);
        if ($_SERVER['REQUEST_METHOD'] !== 'POST' || strlen($body) > 65536) {
            http_response_code(400);
            exit;
        }
        if (!Delivery::signed((string) Configuration::get('EPICCMS_SECRET'), (string) ($_SERVER['HTTP_EPIC_SIGNATURE'] ?? ''), $body)) {
            http_response_code(401);
            exit;
        }
        try {
            $this->module->delivery()?->invalidate();
        } catch (\RuntimeException) {
            http_response_code(503);
            exit;
        }
        http_response_code(204);
        exit;
    }
}
