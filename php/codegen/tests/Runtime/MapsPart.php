<?php

declare(strict_types=1);

namespace Seampact\Codegen\Tests\Runtime;

/** The generated `Part` of `MapsContract`, whose wire member `x/y` has another PHP name. */
final class MapsPart
{
    public function __construct(
        public readonly string $partId,
        public readonly ?int $xY = null,
    ) {
    }
}
