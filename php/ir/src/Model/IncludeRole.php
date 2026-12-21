<?php

// Generated from packages/core/spec/schemas/ir by scripts/ir-models for IR revision 6. Do not edit.
// Regenerate: node --import ./scripts/ir-models/register.ts scripts/ir-models/cli.ts --write

declare(strict_types=1);

namespace Seampact\Ir\Model;

final readonly class IncludeRole
{
    /**
     * @param IncludePlacement $in
     * @param string $name
     * @param IncludeStyle $style
     */
    public function __construct(
        public IncludePlacement $in,
        public string $name,
        public IncludeStyle $style,
    ) {
    }

    public static function fromJson(mixed $value): self
    {
        $members = IrHydration::object($value, 'IncludeRole');

        return new self(
            in: IncludePlacement::fromJson(IrHydration::required($members, 'in', 'IncludeRole')),
            name: IrHydration::string(IrHydration::required($members, 'name', 'IncludeRole'), 'IncludeRole.name'),
            style: IncludeStyle::fromJson(IrHydration::required($members, 'style', 'IncludeRole')),
        );
    }

    public function toJson(): \stdClass
    {
        $json = new \stdClass();
        $json->{'in'} = $this->in->toJson();
        $json->{'name'} = $this->name;
        $json->{'style'} = $this->style->toJson();
        return $json;
    }
}
