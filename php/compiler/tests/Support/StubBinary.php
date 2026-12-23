<?php

declare(strict_types=1);

namespace Seampact\Compiler\Tests\Support;

use PHPUnit\Framework\Assert;

/**
 * Shell scripts that stand in for the seampact binary, so the pin, copy and pass-through rules are tested
 * without a build of the binary. POSIX only: `/bin/sh` runs them.
 */
final class StubBinary
{
    public static function script(string $path, string $body): string
    {
        Assert::assertNotFalse(file_put_contents($path, "#!/bin/sh\n{$body}\n"));
        Assert::assertTrue(chmod($path, 0700));

        return $path;
    }

    public static function sha256(string $path): string
    {
        $hash = hash_file('sha256', $path);
        Assert::assertIsString($hash);

        return $hash;
    }
}
