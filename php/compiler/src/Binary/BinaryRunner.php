<?php

declare(strict_types=1);

namespace Seampact\Compiler\Binary;

/**
 * Starts the private binary copy through `proc_open` with an array command, so no shell reads the arguments. The
 * binary inherits standard input, and writes to the given streams itself.
 */
final class BinaryRunner
{
    // What the child of `proc_open` exits with when the file cannot be executed; the binary itself never does.
    private const EXIT_NOT_EXECUTED = 127;

    private const EXIT_SIGNAL_BASE = 128;

    private const POLL_MICROSECONDS = 5_000;

    private function __construct()
    {
    }

    /**
     * @param list<string> $arguments
     * @param array<string, string> $environment
     * @param resource $stdout
     * @param resource $stderr
     * @return int the binary's exit code, or 128 plus the signal that stopped it, as a shell reports it
     * @throws BinaryRefusedException `binary.cache-unsafe`, `binary.hash-mismatch` or `binary.start-failed`
     */
    public static function run(InstalledBinary $binary, array $arguments, string $directory, array $environment, $stdout, $stderr): int
    {
        $binary->refuseUnlessIntact();

        // The warning of a failed start is replaced by the refusal below.
        $process = @proc_open([$binary->path, ...$arguments], [1 => $stdout, 2 => $stderr], $pipes, $directory, $environment, ['bypass_shell' => true]);
        if (!is_resource($process)) {
            throw self::startFailed($binary, error_get_last()['message'] ?? 'no reason given');
        }

        $status = self::waitForExit($process);
        if ($status['signaled']) {
            return self::EXIT_SIGNAL_BASE + $status['termsig'];
        }

        if ($status['exitcode'] === self::EXIT_NOT_EXECUTED) {
            throw self::startFailed($binary, 'the system could not execute it');
        }

        return $status['exitcode'];
    }

    /**
     * No deadline: `seampact test` serves for as long as the command it runs.
     *
     * @param resource $process
     * @return array{exitcode: int, signaled: bool, termsig: int}
     */
    private static function waitForExit($process): array
    {
        // Only the first status after the exit carries the exit code and the signal.
        while (($status = proc_get_status($process))['running']) {
            usleep(self::POLL_MICROSECONDS);
        }

        proc_close($process);

        return $status;
    }

    private static function startFailed(InstalledBinary $binary, string $reason): BinaryRefusedException
    {
        return BinaryRefusedException::of(
            BinaryFailureCode::StartFailed,
            "The seampact binary '{$binary->path}' did not start: {$reason}.",
            'Check that its directory is not mounted `noexec`, and that the binary is a seampact build for this system.',
        );
    }
}
