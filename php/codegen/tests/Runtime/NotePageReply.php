<?php

declare(strict_types=1);

namespace Seampact\Codegen\Tests\Runtime;

/** The 200 result of `listNotes` in `NotesRelationshipsContract`: its page, the notes as `items` and their `total`. */
final readonly class NotePageReply
{
    public function __construct(public object $body)
    {
    }
}
