<?php declare(strict_types=1);

namespace EpicPick\EpicCms\ScheduledTask;

use Shopware\Core\Framework\MessageQueue\ScheduledTask\ScheduledTask;

/** Safety net behind the webhook: a full page synchronisation every hour. */
final class SyncPagesTask extends ScheduledTask
{
    public static function getTaskName(): string
    {
        return 'epiccms.sync_pages';
    }

    public static function getDefaultInterval(): int
    {
        return 3600;
    }
}
