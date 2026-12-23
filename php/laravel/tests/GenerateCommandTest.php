<?php

declare(strict_types=1);

namespace Seampact\Laravel\Tests;

use Composer\Autoload\ClassLoader;
use Illuminate\Filesystem\Filesystem;
use Illuminate\Foundation\Application;
use PHPUnit\Framework\Attributes\RequiresOperatingSystemFamily;
use PHPUnit\Framework\Attributes\RunInSeparateProcess;
use PHPUnit\Framework\TestCase;
use Seampact\Laravel\GenerateCommand;
use Symfony\Component\Console\Input\ArrayInput;
use Symfony\Component\Console\Output\BufferedOutput;

/** `seampact:generate` runs the pinned binary from the app's directory, or names the package to install. */
#[RequiresOperatingSystemFamily('Linux')]
final class GenerateCommandTest extends TestCase
{
    private const BINARY_EXIT_CODE = 3;

    private string $project;

    private string|false $cacheBefore;

    protected function setUp(): void
    {
        // Below the package, not the shared temporary directory, where the binary cache is refused.
        $this->project = dirname(__DIR__) . '/.phpunit.cache/generate-' . bin2hex(random_bytes(6));
        mkdir($this->project, 0700, true);
        $this->cacheBefore = getenv('COMPOSER_CACHE_DIR');
        putenv("COMPOSER_CACHE_DIR={$this->project}/cache");
    }

    protected function tearDown(): void
    {
        putenv($this->cacheBefore === false ? 'COMPOSER_CACHE_DIR' : "COMPOSER_CACHE_DIR={$this->cacheBefore}");
        (new Filesystem())->deleteDirectory($this->project);
    }

    public function testRunsTheBinaryFromTheAppDirectoryWithItsOptionsAndExitCode(): void
    {
        $script = "#!/bin/sh\nprintf '%s\\n' \"$@\" > arguments\nexit " . self::BINARY_EXIT_CODE . "\n";
        file_put_contents("{$this->project}/seampact", $script);
        file_put_contents("{$this->project}/composer.json", json_encode(['extra' => ['seampact' => [
            'binary' => ['path' => 'seampact', 'sha256' => hash('sha256', $script)],
            'phpPatched' => true,
        ]]], JSON_THROW_ON_ERROR));

        [$exitCode] = $this->runCommand(['--force' => true, '--config' => 'other.yaml']);

        self::assertSame(self::BINARY_EXIT_CODE, $exitCode);
        self::assertStringEqualsFile("{$this->project}/arguments", "generate\n--force\n--config\nother.yaml\n");
    }

    #[RunInSeparateProcess]
    public function testNamesThePackageToInstallWhenTheLauncherIsMissing(): void
    {
        foreach (ClassLoader::getRegisteredLoaders() as $loader) {
            $loader->setPsr4('Seampact\\Compiler\\', []);
        }

        [$exitCode, $output] = $this->runCommand([]);

        self::assertSame(1, $exitCode);
        self::assertStringStartsWith('binary.package-missing: ', $output);
        self::assertStringContainsString('Fix: Run `composer require --dev seampact/compiler`.', $output);
    }

    /**
     * @param array<string, string|bool> $options
     * @return array{int, string} the exit code and what the command itself wrote
     */
    private function runCommand(array $options): array
    {
        $command = new GenerateCommand();
        $command->setLaravel(new Application($this->project));
        $output = new BufferedOutput();

        return [$command->run(new ArrayInput($options), $output), $output->fetch()];
    }
}
