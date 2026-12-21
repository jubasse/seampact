<?php

declare(strict_types=1);

namespace Seampact\Codegen\Tests\Runtime;

/**
 * An app resource over a note, as a generated JSON:API resource class gives it: the record by wire name, with each
 * relationship it holds under its field and none it does not hold.
 */
final class RelationshipsNoteResource
{
    /** @param array<string, mixed> $record */
    public function __construct(
        private readonly array $record,
    ) {
    }

    /** @return array<string, mixed> */
    public function seampactRecord(): array
    {
        return $this->record;
    }
}
