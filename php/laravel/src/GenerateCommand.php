<?php

declare(strict_types=1);

namespace Seampact\Laravel;

use Illuminate\Console\Command;
use Seampact\Compiler\Launcher;
use Seampact\Laravel\Runtime\ContractServiceProvider;

/**
 * `php artisan seampact:generate`: runs the seampact binary's `generate` from the app's base path through the launcher
 * of `seampact/compiler`, a development dependency of the app, so it generates its contract code without leaving
 * artisan.
 */
final class GenerateCommand extends Command
{
    private const PACKAGE_MISSING = 'binary.package-missing: seampact:generate runs the seampact binary of the package '
        . 'seampact/compiler, which is not installed. Fix: Run `composer require --dev seampact/compiler`.';

    /** @var string */
    protected $signature = ContractServiceProvider::GENERATE_COMMAND . ' {--force : Overwrite generated files edited by hand} {--config= : The seampact config file to read, relative to the base path of the app}';

    /** @var string */
    protected $description = 'Generate the contract code of every seampact target entry of the app.';

    public function handle(): int
    {
        if (!class_exists(Launcher::class)) {
            $this->output->getErrorStyle()->writeln(self::PACKAGE_MISSING);

            return self::FAILURE;
        }

        $arguments = ['generate'];
        if ($this->option('force') === true) {
            $arguments[] = '--force';
        }
        $config = $this->option('config');
        if (is_string($config) && $config !== '') {
            array_push($arguments, '--config', $config);
        }

        return Launcher::run($arguments, $this->laravel->basePath(), $this->laravel->basePath('vendor'), getenv(), STDOUT, STDERR);
    }
}
