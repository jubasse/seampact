<?php

// Generated from packages/core/spec/schemas/ir by scripts/ir-models for IR revision 6. Do not edit.
// Regenerate: node --import ./scripts/ir-models/register.ts scripts/ir-models/cli.ts --write

declare(strict_types=1);

namespace Seampact\Ir\Model;

/** The request roles of a format. */
final readonly class FormatRequest
{
    /**
     * @param IncludeRole|null $include
     */
    public function __construct(
        public ?IncludeRole $include = null,
    ) {
    }

    public static function fromJson(mixed $value): self
    {
        $members = IrHydration::object($value, 'FormatRequest');

        return new self(
            include: IrHydration::optional($members, 'include', static fn (mixed $item): IncludeRole => IncludeRole::fromJson($item)),
        );
    }

    public function toJson(): \stdClass
    {
        $json = new \stdClass();
        if ($this->include !== null) {
            $json->{'include'} = $this->include->toJson();
        }
        return $json;
    }
}
