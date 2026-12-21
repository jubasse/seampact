<?php

declare(strict_types=1);

namespace Seampact\Codegen\Tests\Runtime;

use Seampact\Hooks\Field;

/** The generated class of the `Note` schema of `NotesRelationshipsContract`: its to-many `tags` and to-one `mainTag` and `parent`. */
final readonly class RelationshipsNote
{
    /**
     * @param ?list<object> $tags
     * @param ?Field<object> $mainTag
     * @param ?Field<object> $parent
     */
    public function __construct(
        public string $noteId,
        public string $title,
        public ?array $tags = null,
        public ?Field $mainTag = null,
        public ?Field $parent = null,
    ) {
    }
}
