<?php

// Generated from packages/core/spec/schemas/ir by scripts/ir-models for IR revision 6. Do not edit.
// Regenerate: node --import ./scripts/ir-models/register.ts scripts/ir-models/cli.ts --write

declare(strict_types=1);

namespace Seampact\Ir\Model;

/** An object grouping the elements of an array slot by a text key, each member an array of `as` (ADR 0002 section 13). */
final readonly class GroupTemplate extends Template
{
    /** The tag member 'kind': fixed to 'group'. */
    public string $kind;

    /**
     * @param string $of
     * @param GroupKey $by
     * @param Template $as
     */
    public function __construct(
        public string $of,
        public GroupKey $by,
        public Template $as,
    ) {
        $this->kind = 'group';
    }

    public static function fromJson(mixed $value): self
    {
        $members = IrHydration::object($value, 'GroupTemplate');
        IrHydration::tag($members, 'kind', 'group', 'GroupTemplate');

        return new self(
            of: IrHydration::string(IrHydration::required($members, 'of', 'GroupTemplate'), 'GroupTemplate.of'),
            by: GroupKey::fromJson(IrHydration::required($members, 'by', 'GroupTemplate')),
            as: Template::fromJson(IrHydration::required($members, 'as', 'GroupTemplate')),
        );
    }

    public function toJson(): \stdClass
    {
        $json = new \stdClass();
        $json->{'kind'} = $this->kind;
        $json->{'of'} = $this->of;
        $json->{'by'} = $this->by->toJson();
        $json->{'as'} = $this->as->toJson();
        return $json;
    }

    public function tag(): string
    {
        return $this->kind;
    }
}
