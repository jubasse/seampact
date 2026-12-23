<?php

declare(strict_types=1);

namespace Seampact\Compiler\Tests\Support;

use Seampact\Compiler\Binary\PathFact;
use Seampact\Compiler\Binary\PathFacts;
use Seampact\Compiler\Binary\PosixPathFacts;

/**
 * The real facts below a test's own directory, and a root-owned private directory above it: the system temporary
 * directory is shared (mode 1777), which the cache rule rightly refuses, so a test cache lives under it this way.
 */
final readonly class TrustedAncestorFacts implements PathFacts
{
    private PosixPathFacts $real;

    public function __construct(private string $testDirectory)
    {
        $this->real = new PosixPathFacts();
    }

    public function of(string $path): ?PathFact
    {
        $absolute = str_starts_with($path, '/') ? $path : getcwd() . '/' . $path;

        if (str_starts_with($absolute . '/', $this->testDirectory . '/')) {
            return $this->real->of($path);
        }

        return new PathFact(false, 0, 0, 0755);
    }

    public function currentUid(): int
    {
        return $this->real->currentUid();
    }

    public function currentGid(): int
    {
        return $this->real->currentGid();
    }
}
