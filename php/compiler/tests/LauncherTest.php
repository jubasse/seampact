<?php

declare(strict_types=1);

namespace Seampact\Compiler\Tests;

use PHPUnit\Framework\Attributes\RequiresOperatingSystemFamily;
use PHPUnit\Framework\TestCase;
use Seampact\Compiler\Binary\PosixCacheSafety;
use Seampact\Compiler\Launcher;
use Seampact\Compiler\Tests\Support\StubBinary;
use Seampact\Compiler\Tests\Support\TemporaryDirectory;
use Seampact\Compiler\Tests\Support\TrustedAncestorFacts;

/**
 * The launcher runs the private copy of the pinned binary and passes its arguments, environment, output and exit code
 * through; it writes one message of its own only when the binary does not run.
 */
#[RequiresOperatingSystemFamily('Linux')]
final class LauncherTest extends TestCase
{
    private const PATCHED_PHP = '8.5.12';

    private const OTHER_SHA256 = '0000000000000000000000000000000000000000000000000000000000000000';

    private string $project;

    protected function setUp(): void
    {
        $this->project = TemporaryDirectory::create('seampact-launcher-');
    }

    protected function tearDown(): void
    {
        TemporaryDirectory::remove($this->project);
    }

    public function testPassesArgumentsOutputAndExitCodeThroughUnchanged(): void
    {
        $this->pin('printf "[%s]" "$@"; printf "a diagnostic\033[31m" >&2; exit 2');

        [$exitCode, $stdout, $stderr] = $this->launch(['generate', '--config', 'a file $HOME;.yaml', '', '--unknown']);

        self::assertSame(2, $exitCode);
        self::assertSame('[generate][--config][a file $HOME;.yaml][][--unknown]', $stdout);
        self::assertSame("a diagnostic\033[31m", $stderr);
    }

    public function testRunsFromTheProjectDirectoryWithTheWholeEnvironment(): void
    {
        $this->pin('pwd; printf %s "$HTTPS_PROXY"');

        [$exitCode, $stdout] = $this->launch([], ['HTTPS_PROXY' => 'http://proxy.test']);

        self::assertSame(0, $exitCode);
        self::assertSame("{$this->project}\nhttp://proxy.test", $stdout);
    }

    public function testRunsThePrivateCopyInAnOwnerOnlyCacheWhateverTheUmask(): void
    {
        $sha256 = $this->pin('printf %s "$0"');
        $previous = umask(0);

        try {
            [, $stdout] = $this->launch([]);
        } finally {
            umask($previous);
        }

        self::assertSame("{$this->project}/cache/seampact/{$sha256}/seampact", $stdout);
        self::assertSame(0700, fileperms("{$this->project}/cache/seampact") & 0777);
        self::assertSame(0700, fileperms(dirname($stdout)) & 0777);
    }

    public function testRunsTheRealPathOfACacheReachedThroughALink(): void
    {
        $sha256 = $this->pin('printf %s "$0"');
        mkdir("{$this->project}/private", 0700);
        symlink("{$this->project}/private", "{$this->project}/cache");

        [, $stdout] = $this->launch([]);

        self::assertSame("{$this->project}/private/seampact/{$sha256}/seampact", $stdout);
    }

    public function testReportsTheSignalThatStoppedTheBinaryAsAShellDoes(): void
    {
        $this->pin('kill -9 $$');

        self::assertSame([128 + 9, '', ''], $this->launch([]));
    }

    public function testRefusesAWrongHashWithItsFixAndNeverStarts(): void
    {
        $this->pin('echo started', self::OTHER_SHA256);

        $this->assertRefused('binary.hash-mismatch');
    }

    public function testRefusesASourceChangedBehindAWarmCache(): void
    {
        $sha256 = $this->pin('echo first');
        $this->launch([]);
        $this->pin('echo second', $sha256);

        $this->assertRefused('binary.hash-mismatch');
    }

    public function testReplacesACachedCopyChangedAfterItsInstall(): void
    {
        $sha256 = $this->pin('echo pinned');
        $this->launch([]);
        StubBinary::script("{$this->project}/cache/seampact/{$sha256}/seampact", 'echo tampered');

        self::assertSame([0, "pinned\n", ''], $this->launch([]));
    }

    public function testRefusesACacheOthersCanWrite(): void
    {
        $this->pin('echo started');
        mkdir("{$this->project}/cache");
        chmod("{$this->project}/cache", 0777);

        $this->assertRefused('binary.cache-unsafe');
    }

    public function testRefusesARelativeCacheVariable(): void
    {
        $this->pin('echo started');

        $this->assertRefused('binary.cache-unavailable', ['COMPOSER_CACHE_DIR' => 'cache']);
    }

    public function testRefusesAProjectWithNoBinary(): void
    {
        TemporaryDirectory::write($this->project, 'composer.json', '{}');

        $this->assertRefused('binary.unpublished');
    }

    public function testRefusesABinaryOfAnotherPlatform(): void
    {
        TemporaryDirectory::write($this->project, 'seampact', "\xcf\xfa\xed\xfe\x0c\0\0\x01");
        $this->writePin(StubBinary::sha256("{$this->project}/seampact"));

        $this->assertRefused('binary.platform-mismatch');
    }

    public function testRefusesAFileTheSystemCannotExecute(): void
    {
        TemporaryDirectory::write($this->project, 'seampact', "#!/no/such/interpreter\n");
        $this->writePin(StubBinary::sha256("{$this->project}/seampact"));

        $this->assertRefused('binary.start-failed');
    }

    public function testRefusesToGenerateOrCheckOnAnUnpatchedPhpBeforeResolvingTheBinary(): void
    {
        TemporaryDirectory::write($this->project, 'composer.json', '{}');

        foreach (['generate', 'check'] as $command) {
            [$exitCode, , $stderr] = $this->launch([$command], [], '8.5.4');

            self::assertSame(Launcher::EXIT_REFUSED, $exitCode);
            self::assertStringStartsWith('php.unpatched: PHP 8.5.4 lacks', $stderr);
        }
    }

    public function testRunsTheOtherCommandsOnAnUnpatchedPhp(): void
    {
        $this->pin('echo ran');

        self::assertSame([0, "ran\n", ''], $this->launch(['lint'], [], '8.5.4'));
    }

    public function testGeneratesOnABackportedPhpTheRootPackageVouchesFor(): void
    {
        $this->pin('echo ran', extra: ['phpPatched' => true]);

        self::assertSame([0, "ran\n", ''], $this->launch(['generate'], [], '8.5.4'));
    }

    /**
     * @param array<string, mixed> $extra other keys of `extra.seampact`
     * @return string the SHA-256 of the stub binary
     */
    private function pin(string $script, ?string $sha256 = null, array $extra = []): string
    {
        $actual = StubBinary::sha256(StubBinary::script("{$this->project}/seampact", $script));
        $this->writePin($sha256 ?? $actual, $extra);

        return $actual;
    }

    /** @param array<string, mixed> $extra */
    private function writePin(string $sha256, array $extra = []): void
    {
        TemporaryDirectory::write($this->project, 'composer.json', json_encode(
            ['extra' => ['seampact' => ['binary' => ['path' => 'seampact', 'sha256' => $sha256], ...$extra]]],
            JSON_THROW_ON_ERROR,
        ));
    }

    /** @param array<string, string> $environment */
    private function assertRefused(string $code, array $environment = []): void
    {
        [$exitCode, $stdout, $stderr] = $this->launch(['generate'], $environment);

        self::assertSame(Launcher::EXIT_REFUSED, $exitCode);
        self::assertSame('', $stdout);
        self::assertMatchesRegularExpression('/^' . preg_quote($code, '/') . ': .+ Fix: .+\n$/D', $stderr);
    }

    /**
     * @param list<string> $arguments
     * @param array<string, string> $environment
     * @return array{int, string, string} the exit code, standard output and standard error
     */
    private function launch(array $arguments, array $environment = [], string $phpVersion = self::PATCHED_PHP): array
    {
        $stdout = tmpfile();
        $stderr = tmpfile();
        self::assertIsResource($stdout);
        self::assertIsResource($stderr);

        $exitCode = Launcher::run(
            $arguments,
            $this->project,
            "{$this->project}/vendor",
            [...['COMPOSER_CACHE_DIR' => "{$this->project}/cache"], ...$environment],
            $stdout,
            $stderr,
            new PosixCacheSafety(new TrustedAncestorFacts($this->project)),
            $phpVersion,
        );

        return [$exitCode, self::written($stdout), self::written($stderr)];
    }

    /** @param resource $stream */
    private static function written($stream): string
    {
        rewind($stream);

        return (string) stream_get_contents($stream);
    }
}
