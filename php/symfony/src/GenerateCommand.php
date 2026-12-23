<?php

declare(strict_types=1);

namespace Seampact\Symfony;

use Seampact\Compiler\Launcher;
use Seampact\Symfony\Runtime\Regeneration;
use Symfony\Component\Console\Attribute\AsCommand;
use Symfony\Component\Console\Command\Command;
use Symfony\Component\Console\Input\InputInterface;
use Symfony\Component\Console\Input\InputOption;
use Symfony\Component\Console\Output\ConsoleOutputInterface;
use Symfony\Component\Console\Output\OutputInterface;

/**
 * `bin/console seampact:generate`: runs the seampact binary's `generate` from the app's project directory through the
 * launcher of `seampact/compiler`, a development dependency of the app, so it generates its contract code without
 * leaving the console.
 */
#[AsCommand(name: Regeneration::COMMAND, description: 'Generate the contract code of every seampact target entry of the app.')]
final class GenerateCommand extends Command
{
    private const PACKAGE_MISSING = 'binary.package-missing: seampact:generate runs the seampact binary of the package '
        . 'seampact/compiler, which is not installed. Fix: Run `composer require --dev seampact/compiler`.';

    public function __construct(private readonly string $projectDirectory)
    {
        parent::__construct();
    }

    protected function configure(): void
    {
        $this->addOption('force', null, InputOption::VALUE_NONE, 'Overwrite generated files edited by hand');
        $this->addOption('config', null, InputOption::VALUE_REQUIRED, 'The seampact config file to read, relative to the project directory of the app');
    }

    protected function execute(InputInterface $input, OutputInterface $output): int
    {
        if (!class_exists(Launcher::class)) {
            $errorOutput = $output instanceof ConsoleOutputInterface ? $output->getErrorOutput() : $output;
            $errorOutput->writeln(self::PACKAGE_MISSING);

            return self::FAILURE;
        }

        $arguments = ['generate'];
        if ($input->getOption('force') === true) {
            $arguments[] = '--force';
        }
        $config = $input->getOption('config');
        if (is_string($config) && $config !== '') {
            array_push($arguments, '--config', $config);
        }

        return Launcher::run($arguments, $this->projectDirectory, $this->projectDirectory . '/vendor', getenv(), STDOUT, STDERR);
    }
}
