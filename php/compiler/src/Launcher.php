<?php

declare(strict_types=1);

namespace Seampact\Compiler;

use Seampact\Compiler\Binary\BinaryRefusedException;
use Seampact\Compiler\Binary\BinaryRunner;
use Seampact\Compiler\Binary\CacheSafety;
use Seampact\Compiler\Binary\CompilerBinary;
use Seampact\Compiler\Binary\HostPlatform;
use Seampact\Compiler\Binary\RootPackage;

/**
 * The `seampact` command of a PHP project: gets the binary the root package pins, checks it and runs it from the
 * project directory. The arguments, the output and the exit code are the binary's own; the launcher only writes its
 * own refusals, on standard error, with the exit code 1. Nothing runs on `composer install`: there is no Composer
 * plugin.
 */
final class Launcher
{
    public const EXIT_REFUSED = 1;

    private function __construct()
    {
    }

    /**
     * @param list<string> $arguments the arguments after the command name, given to the binary unchanged
     * @param string $projectDirectory the root package's directory, where the binary runs
     * @param array<string, string> $environment the variables of this process, given to the binary unchanged
     * @param resource $stdout
     * @param resource $stderr
     * @param ?CacheSafety $safety the host's cache rule unless a test injects one
     */
    public static function run(
        array $arguments,
        string $projectDirectory,
        string $vendorDirectory,
        array $environment,
        $stdout,
        $stderr,
        ?CacheSafety $safety = null,
    ): int {
        try {
            $binary = CompilerBinary::install(
                RootPackage::locate($projectDirectory, $environment),
                $vendorDirectory,
                HostPlatform::current(),
                $environment,
                safety: $safety,
            );

            return BinaryRunner::run($binary, $arguments, $projectDirectory, $environment, $stdout, $stderr);
        } catch (BinaryRefusedException $refused) {
            fwrite($stderr, $refused->getMessage() . "\n");

            return self::EXIT_REFUSED;
        }
    }
}
