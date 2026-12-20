<?php declare(strict_types=1);

namespace EpicPick\EpicCms\Command;

use EpicPick\EpicCms\Sync\PageSync;
use Shopware\Core\Framework\Context;
use Symfony\Component\Console\Attribute\AsCommand;
use Symfony\Component\Console\Command\Command;
use Symfony\Component\Console\Input\InputInterface;
use Symfony\Component\Console\Output\OutputInterface;

#[AsCommand(name: 'epiccms:sync-pages', description: 'Creates or updates landing pages from published EpicCMS pages')]
final class SyncPagesCommand extends Command
{
    public function __construct(private readonly PageSync $sync)
    {
        parent::__construct();
    }

    protected function execute(InputInterface $input, OutputInterface $output): int
    {
        $result = $this->sync->syncAll(Context::createCLIContext());
        $output->writeln(sprintf('%d page(s) synchronised, %d deactivated', $result['synced'], $result['deactivated']));

        return Command::SUCCESS;
    }
}
