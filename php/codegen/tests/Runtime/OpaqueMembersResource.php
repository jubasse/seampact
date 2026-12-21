<?php

declare(strict_types=1);

namespace Seampact\Codegen\Tests\Runtime;

/** An app resource over a model: it holds no schema member itself and gives its record by wire name through `seampactRecord()`. */
final class OpaqueMembersResource
{
    public function __construct(
        public readonly \stdClass $resource,
    ) {
    }

    /** @return array<string, mixed> */
    public function seampactRecord(): array
    {
        return ['payload' => $this->resource->payload, 'meta' => $this->resource->meta];
    }
}
