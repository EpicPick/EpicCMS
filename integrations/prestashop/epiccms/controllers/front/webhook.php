<?php

use EpicPick\Presta\Delivery;

if (!defined('_PS_VERSION_')) {
    exit;
}

/** Signed EpicCMS webhook: clears the entries of the published or withdrawn content and path. */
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
            $event = json_decode($body, true);
            $data = is_array($event) && is_array($event['data'] ?? null) ? $event['data'] : [];
            $this->module->delivery()?->invalidate($data['contentId'] ?? null, $data['path'] ?? null);
        } catch (\RuntimeException) {
            http_response_code(503);
            exit;
        }
        http_response_code(204);
        exit;
    }
}
