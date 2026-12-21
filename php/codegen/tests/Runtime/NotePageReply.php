<?php

declare(strict_types=1);

namespace Seampact\Codegen\Tests\Runtime;

/** The 200 result of `listNotes` in `NotesRelationshipsContract`: its page of notes and their total. */
final readonly class NotePageReply
{
    /** @param list<object> $items */
    public function __construct(public array $items, public int $total)
    {
    }
}
