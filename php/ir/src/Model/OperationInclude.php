<?php

// Generated from packages/core/spec/schemas/ir by scripts/ir-models for IR revision 6. Do not edit.
// Regenerate: node --import ./scripts/ir-models/register.ts scripts/ir-models/cli.ts --write

declare(strict_types=1);

namespace Seampact\Ir\Model;

/** The derived include query parameter, also listed in params.query with derivedFrom 'format.include' (invariant ir.operation.include). */
final readonly class OperationInclude
{
    /**
     * @param string $param
     * @param DerivedFrom $derivedFrom
     */
    public function __construct(
        public string $param,
        public DerivedFrom $derivedFrom,
    ) {
    }

    public static function fromJson(mixed $value): self
    {
        $members = IrHydration::object($value, 'OperationInclude');

        return new self(
            param: IrHydration::string(IrHydration::required($members, 'param', 'OperationInclude'), 'OperationInclude.param'),
            derivedFrom: DerivedFrom::fromJson(IrHydration::required($members, 'derivedFrom', 'OperationInclude')),
        );
    }

    public function toJson(): \stdClass
    {
        $json = new \stdClass();
        $json->{'param'} = $this->param;
        $json->{'derivedFrom'} = $this->derivedFrom->toJson();
        return $json;
    }
}
