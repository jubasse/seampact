<?php

declare(strict_types=1);

namespace Seampact\Codegen\Tests\Runtime;

/** The generated class of the `Tag` schema of `NotesRelationshipsContract`, with its own to-many `notes`. */
final readonly class RelationshipsTag
{
    /** @param ?list<object> $notes */
    public function __construct(
        public string $tagId,
        public string $label,
        public ?array $notes = null,
    ) {
    }
}
