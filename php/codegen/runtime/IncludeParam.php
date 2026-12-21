<?php

declare(strict_types=1);

namespace Seampact\Codegen\Runtime;

/**
 * The include request role of a format (grammar 07): the relationship names a request asks the boundary to render,
 * read in the role's style, and the refusal of the key on an operation of that format that derives no include parameter.
 */
final class IncludeParam
{
    private const QUERY_PART = 'query';
    private const COMMA_STYLE = 'comma';
    private const TYPE_RULE = 'type';
    private const PATTERN_RULE = 'pattern';
    private const UNKNOWN_KEYS_RULE = 'unknownKeys';

    private function __construct()
    {
    }

    /** The query key of the include role of the operation's format; null when the format declares none. */
    public static function queryName(BoundaryState $state): ?string
    {
        return Ir::string(self::role($state), 'name');
    }

    /**
     * The requested relationship names, duplicates removed in request order: `include=` is the empty set; the comma
     * key sent twice, an unknown name (a dotted path included) or an empty item in a non-empty value is a 400.
     *
     * @param list<string> $rawValues the key's values as received, not yet form-decoded
     * @return list<string>
     * @throws ContractRefusal
     */
    public static function requested(BoundaryState $state, string $name, array $rawValues): array
    {
        $operation = $state->contract->operation($state->operationId);
        if (Ir::map($operation, 'include') === []) {
            throw AccessSteps::schemaInvalid($state, [self::issue("/{$name}", self::UNKNOWN_KEYS_RULE)]);
        }

        $isComma = (Ir::string(self::role($state), 'style') ?? self::COMMA_STYLE) === self::COMMA_STYLE;
        if ($isComma && count($rawValues) > 1) {
            throw AccessSteps::schemaInvalid($state, [self::issue("/{$name}", self::TYPE_RULE)]);
        }
        if ($rawValues === [''] || $rawValues === []) {
            return [];
        }

        // A comma list splits on raw commas only: an encoded `%2C` is data within one name.
        $items = array_map(urldecode(...), $isComma ? explode(',', $rawValues[0]) : $rawValues);
        $known = array_map(static fn (array $relationship): string => Ir::string($relationship, 'name') ?? '', Ir::maps(Ir::map($operation, 'resource'), 'relationships'));

        $issues = [];
        foreach ($items as $index => $item) {
            if (!in_array($item, $known, true)) {
                $issues[] = self::issue("/{$name}/{$index}", self::PATTERN_RULE);
            }
        }
        if ($issues !== []) {
            throw AccessSteps::schemaInvalid($state, $issues);
        }

        return array_values(array_unique($items));
    }

    /** @return array<array-key, mixed> */
    private static function role(BoundaryState $state): array
    {
        return Ir::map(Ir::map($state->contract->format($state->operationId), 'request'), 'include');
    }

    /** @return array{in: string, pointer: string, rule: string} */
    private static function issue(string $pointer, string $rule): array
    {
        return ['in' => self::QUERY_PART, 'pointer' => $pointer, 'rule' => $rule];
    }
}
