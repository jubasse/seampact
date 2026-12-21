<?php

declare(strict_types=1);

namespace Seampact\Codegen\Tests\Runtime;

/** The 200 result of `getNote` in `NotesRelationshipsContract`. */
final readonly class NoteReply
{
    public function __construct(public object $body)
    {
    }
}
