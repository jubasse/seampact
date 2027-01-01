<?php

declare(strict_types=1);

namespace Seampact\Codegen\Tests\Runtime;

/** The generated `Board` of `MapsContract`: a map is a PHP array keyed by string. */
final class MapsBoard
{
    /**
     * @param array<array-key, MapsPart> $byName
     * @param ?array<array-key, array<array-key, MapsPart>> $grid
     * @param ?array<array-key, ?\DateTimeImmutable> $dates
     * @param ?array<array-key, list<MapsPart>> $lists
     * @param ?list<array<array-key, MapsPart>> $listOfMaps
     */
    public function __construct(
        public readonly array $byName,
        public readonly ?array $grid = null,
        public readonly ?array $dates = null,
        public readonly ?array $lists = null,
        public readonly ?array $listOfMaps = null,
    ) {
    }
}
